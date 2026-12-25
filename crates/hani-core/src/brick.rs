// SPDX-License-Identifier: AGPL-3.0-only

//! Brick geometry, storage and the constants that define the volume lattice.

use std::sync::Arc;

use glam::IVec3;

use crate::tally::{self, Grid, Part};

/// Voxels along one edge of a brick.
///
/// This is a tuning knob, not a magic number. Larger bricks mean fewer
/// allocations but more wasted work on small edits. Every call site must refer
/// to this constant so the whole engine moves together when it changes.
pub const BRICK_DIM: usize = 32;

/// Voxels in a brick.
pub const BRICK_VOXELS: usize = BRICK_DIM * BRICK_DIM * BRICK_DIM;

/// Voxels a brick's apron reaches past each face of the brick: the halo.
///
/// What [`crate::Volume::mesh_brick`] makes for a brick is read from its own
/// voxels and these, and from nothing further. See [`crate::ApronBuffer`]
/// for why the halo exists, and [`crate::mesh::MESH_REACH`] for how far past
/// a change the drawn mesh reaches once the crease shading is counted.
pub const APRON_HALO: usize = 1;

/// Edge length of a brick's sample array once the halo is included.
pub const APRON_DIM: usize = BRICK_DIM + 2 * APRON_HALO;

/// Samples in an apron buffer.
pub const APRON_VOXELS: usize = APRON_DIM * APRON_DIM * APRON_DIM;

/// Narrow band half width, in voxels.
///
/// Distance values are clamped to plus or minus this. Beyond the band the
/// field carries no detail, which is what lets empty and solid regions be
/// stored as a single number instead of an array.
pub const NARROW_BAND: f32 = 3.0;

/// Distance value for a voxel known to be outside the surface, far from it.
pub const OUTSIDE: f32 = NARROW_BAND;

/// Distance value for a voxel known to be inside the surface, far from it.
pub const INSIDE: f32 = -NARROW_BAND;

/// Integer coordinate of a brick in the lattice.
///
/// Brick `c` covers world voxels `c * BRICK_DIM` through
/// `c * BRICK_DIM + BRICK_DIM - 1` inclusive, on every axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BrickCoord(pub IVec3);

// glam's IVec3 has no ordering, but a deterministic order is useful for stable
// iteration and for readable test failures, so derive one from the components.
impl Ord for BrickCoord {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.0.z, self.0.y, self.0.x).cmp(&(other.0.z, other.0.y, other.0.x))
    }
}

impl PartialOrd for BrickCoord {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl BrickCoord {
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self(IVec3::new(x, y, z))
    }

    /// The brick containing a given world voxel.
    ///
    /// Uses floor division so negative coordinates land in the correct brick.
    /// Plain integer division truncates toward zero, which would make bricks
    /// -1 and 0 share a coordinate and silently corrupt the lattice. The
    /// shift is that division, a brick being a power of two across: every
    /// voxel read goes through here, and dividing was a call of its own.
    #[inline]
    pub fn containing(voxel: IVec3) -> Self {
        const { assert!(BRICK_DIM.is_power_of_two()) };
        Self(voxel >> BRICK_DIM.trailing_zeros())
    }

    /// World voxel coordinate of this brick's minimum corner.
    #[inline]
    pub fn origin(self) -> IVec3 {
        self.0 * BRICK_DIM as i32
    }

    /// Inclusive world voxel coordinate of this brick's maximum corner.
    #[inline]
    pub fn max_voxel(self) -> IVec3 {
        self.origin() + IVec3::splat(BRICK_DIM as i32 - 1)
    }

    /// World voxel coordinate of this brick's apron sample `(0, 0, 0)`:
    /// [`APRON_HALO`] below its minimum corner on each axis.
    #[inline]
    pub fn apron_origin(self) -> IVec3 {
        self.origin() - IVec3::splat(APRON_HALO as i32)
    }

    /// How far from the origin a brick coordinate may sit, on any axis.
    ///
    /// Derived rather than chosen: [`Self::origin`] multiplies the coordinate
    /// by [`BRICK_DIM`] and [`Self::max_voxel`] adds the last voxel, so this
    /// is the largest coordinate whose own voxel range still fits in an `i32`.
    /// Beyond it the multiply overflows, which is a panic in a debug build and
    /// a wrapped coordinate in a release one: a brick that silently lands
    /// somewhere else in the model.
    ///
    /// Nothing this build makes comes close: it is 67 million bricks, which at
    /// the shipped 0.25 mm voxel is over five hundred kilometres. A corrupt
    /// file is what reaches it, so every reader of brick coordinates from a
    /// file asks [`Self::within_reach`]: the field's, the mask's and the
    /// paint's.
    pub const REACH: i32 = (i32::MAX - (BRICK_DIM as i32 - 1)) / BRICK_DIM as i32;

    /// Whether the brick is no further than [`Self::REACH`] on every axis.
    ///
    /// Compared against both ends rather than through `abs`, because
    /// `i32::MIN.abs()` overflows: the check would then panic on exactly the
    /// value it exists to refuse.
    pub fn within_reach(self) -> bool {
        let limit = IVec3::splat(Self::REACH);
        !(self.0.cmpgt(limit).any() || self.0.cmplt(-limit).any())
    }
}

/// Index of a voxel within a brick's dense array.
///
/// X is the fastest varying axis, so a run of X values is contiguous and can
/// be copied with a single memcpy. The apron gather relies on this.
#[inline]
pub const fn brick_index(x: usize, y: usize, z: usize) -> usize {
    x + y * BRICK_DIM + z * BRICK_DIM * BRICK_DIM
}

/// How many destination voxels past a source brick's scaled box a
/// nearest-neighbour gather can reach, for a magnification of `ratio`.
///
/// The destination cells that round to the source cell `max` are
/// `[(max - 0.5) * ratio, (max + 0.5) * ratio)`, which is half a ratio past
/// where `ceil(max * ratio)` stops. One voxel covers that up to 2x; past it
/// the paint on every brick's far face was dropped, and so was the mask's.
pub(crate) fn gather_pad(ratio: f32) -> i32 {
    (0.5 * ratio).ceil().max(1.0) as i32
}

/// Index of a sample within an apron buffer. X is the fastest varying axis.
#[inline]
pub const fn apron_index(x: usize, y: usize, z: usize) -> usize {
    x + y * APRON_DIM + z * APRON_DIM * APRON_DIM
}

/// The voxels of a dense brick, shared by every copy of it until one is
/// written: a distance a voxel in the field, a byte in the mask
/// ([`crate::mask::MaskBrick`]), a colour in a layer of paint
/// ([`crate::paint::field::PaintBrick`]).
///
/// A copy of a body was a copy of all its voxels: 15.7 ms for the 30 mm ball
/// the application opens with, as long as seeding it anew (issue 649), and
/// 20.7 more for that ball masked and painted all over (issue 661). Most
/// copies are then changed in a few bricks or in none, so a copy is a second
/// handle on the same voxels, and a brick is copied by the first write to it
/// that finds another handle.
///
/// **There is one way to write, [`Voxels::writable`]**, which the three kinds
/// of brick reach by their `make_dense` and `open`, and it hands out the
/// whole brick: asking whether another holds these voxels is one atomic
/// operation, which is nothing once a brick and would not be once a voxel.
/// To read, this is the array it derefs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voxels<T = f32>(Arc<[T; BRICK_VOXELS]>);

impl<T: Copy> Voxels<T> {
    /// Voxels nobody else holds, every one of them `value`.
    ///
    /// Made in place on the heap and not on the stack, which 128 KB would
    /// overflow on a default thread.
    pub(crate) fn filled(value: T) -> Self {
        let voxels: Arc<[T]> = std::iter::repeat_n(value, BRICK_VOXELS).collect();
        // The length is BRICK_VOXELS by construction, so this cannot fail.
        Voxels(voxels.try_into().ok().expect("length is BRICK_VOXELS"))
    }

    /// Whether these are the very same voxels as `other`'s and not a copy:
    /// then they are equal, and nothing need be read to know it.
    pub(crate) fn shares(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Whether another holds these voxels, so that a write copies them.
    fn is_shared(&self) -> bool {
        Arc::strong_count(&self.0) > 1
    }

    /// The voxels to write, copied first if another holds them, so that what
    /// is written is this holder's alone. **Ask once a brick and never once a
    /// voxel**, and not before something is to change.
    pub(crate) fn writable(&mut self) -> &mut [T; BRICK_VOXELS] {
        let _copying = tally::during(Part::Copying);
        tally::copied(|| if self.is_shared() { size_of_val(&**self) } else { 0 });
        Arc::make_mut(&mut self.0)
    }

    /// These voxels as they are now, for the record of a brick about to be
    /// written.
    ///
    /// One copy is made of voxels nobody else holds, whichever of the two
    /// takes it, and it is the record's: the body goes on writing where it
    /// is. With a clone here the write would move the body's voxels to new
    /// memory every stroke, which measured 10% on a slow drag and twice the
    /// time of a cut through the middle of a ball. Voxels another body shares
    /// are shared by the record too, and the write makes the one copy.
    ///
    /// Another thread may let go of its copy between the count and the write.
    /// The count was then one too many, the record shares, and the write
    /// makes the copy as if the other were still there: one copy either way.
    pub(crate) fn before_a_write(&self) -> Self {
        let mut prior = self.clone();
        // This holder, and the one just made.
        if Arc::strong_count(&self.0) == 2 {
            prior.writable();
        }
        prior
    }
}

impl<T> std::ops::Deref for Voxels<T> {
    type Target = [T; BRICK_VOXELS];

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// The contents of one brick.
///
/// A clone of one is cheap: a tile is its value, and a dense brick's
/// [`Voxels`] are shared until either is written.
///
/// `Uniform` is the VDB tile concept and it is not an optimisation, it is
/// required for correctness. A brick deep inside a solid holds no detail, but
/// its value still has to read as negative when a neighbouring brick gathers
/// its apron. If absent bricks simply defaulted to "outside", every brick on
/// the inner boundary of a solid would grow a spurious surface.
#[derive(Debug, Clone)]
pub enum Brick {
    /// Every voxel holds this value. Costs no allocation.
    Uniform(f32),
    /// Per voxel distance values, indexed by [`brick_index`].
    Dense(Voxels),
}

impl Brick {
    /// Whether two bricks are the very same one, an absent one being nothing
    /// but air: the same voxels and not a copy ([`Voxels::shares`]), or the
    /// same one value. What may be no although the two hold the same.
    pub(crate) fn is_the_very(one: Option<&Brick>, other: Option<&Brick>) -> bool {
        const AIR: Brick = Brick::Uniform(OUTSIDE);
        match (one.unwrap_or(&AIR), other.unwrap_or(&AIR)) {
            (Brick::Dense(one), Brick::Dense(other)) => one.shares(other),
            (Brick::Uniform(one), Brick::Uniform(other)) => one == other,
            _ => false,
        }
    }

    /// A dense brick with every voxel set to `value`: what every dense brick
    /// begins as, to be filled in through [`Brick::make_dense`].
    pub fn dense_filled(value: f32) -> Self {
        Brick::Dense(Voxels::filled(value))
    }

    /// This brick's voxels to write, a tile's made dense first.
    ///
    /// Voxels another brick shares are copied here, so that what is written
    /// is this brick's alone. **Ask once a brick and never once a voxel**:
    /// see [`Voxels`].
    ///
    /// Counted as a visit to every voxel of it ([`crate::tally`]). An edit
    /// that goes to some of them asks [`Brick::open`] and counts its own.
    pub fn make_dense(&mut self) -> &mut [f32; BRICK_VOXELS] {
        tally::visited(Grid::Field, || BRICK_VOXELS);
        self.open()
    }

    /// [`Brick::make_dense`] for a writer that counts what it visits.
    pub(crate) fn open(&mut self) -> &mut [f32; BRICK_VOXELS] {
        if let Brick::Uniform(value) = *self {
            *self = Brick::dense_filled(value);
        }
        match self {
            Brick::Dense(data) => data.writable(),
            Brick::Uniform(_) => unreachable!("just promoted to dense"),
        }
    }

    /// This brick as it is now, for the record of a brick about to be
    /// written: [`Voxels::before_a_write`].
    pub(crate) fn before_a_write(&self) -> Brick {
        match self {
            Brick::Uniform(value) => Brick::Uniform(*value),
            Brick::Dense(data) => Brick::Dense(data.before_a_write()),
        }
    }

    /// Value at a voxel local to this brick. Coordinates must be in range.
    #[inline]
    pub fn get(&self, x: usize, y: usize, z: usize) -> f32 {
        match self {
            Brick::Uniform(value) => *value,
            Brick::Dense(data) => data[brick_index(x, y, z)],
        }
    }

    /// Heap bytes this brick holds, excluding the enum itself.
    ///
    /// **Voxels that are shared are counted in full by each that holds
    /// them.** So a body's bytes are what it can come to once every brick of
    /// it is written, and a sum over bodies, or of a body and its history, is
    /// never less than the memory held. A share of the count would be: the
    /// next write takes 128 KB that no figure had room for.
    #[inline]
    pub fn heap_bytes(&self) -> usize {
        match self {
            Brick::Uniform(_) => 0,
            Brick::Dense(_) => BRICK_VOXELS * size_of::<f32>(),
        }
    }

    /// True if every voxel holds the same value, so the brick can be collapsed
    /// back to a tile and its allocation released.
    pub fn is_collapsible(&self) -> Option<f32> {
        match self {
            Brick::Uniform(value) => Some(*value),
            Brick::Dense(data) => {
                let first = data[0];
                // Only fully saturated bricks are worth collapsing. A brick of
                // uniform mid band values would be surface adjacent and about
                // to be written again.
                if (first == OUTSIDE || first == INSIDE) && data.iter().all(|v| *v == first) {
                    Some(first)
                } else {
                    None
                }
            }
        }
    }
}

/// A brick as undo history keeps it: run length encoded, never read directly.
///
/// **Measured before it was written.** On a 3,100,109 triangle import at
/// 0.168 mm, the 4,265 dense bricks hold 533.1 MB and **86.8% of their voxels
/// are saturated** at `INSIDE` or `OUTSIDE` -- a narrow band field is a thin
/// shell of varying distance wrapped in two enormous constants. Encoded as
/// runs the same bricks come to 121.5 MB, **4.39x smaller**, which is what buys
/// the undo depth: the stroke budget holds four times the strokes for the same
/// bytes, and a body that could not be moved at all now fits with room over.
///
/// **History only, never the live volume.** Sculpting needs random access to
/// every voxel and a run table cannot give it without a search; the live
/// [`Brick`] is untouched and no edit path pays anything for this. The cost is
/// one pass over a brick when it enters history and one when it leaves.
///
/// Runs are `(f32, u16)` packed as six bytes with no padding -- a `struct` of
/// those two would be eight, aligned, and throw away a quarter of the saving.
/// A run is capped at `u16::MAX`, which is twice `BRICK_VOXELS`, so the cap can
/// never split a run that a uniform brick would not have collapsed already.
#[derive(Debug, Clone, PartialEq)]
pub enum StoredBrick {
    /// Every voxel holds this value; the tile case, free as it is live.
    Uniform(f32),
    /// Six bytes per run: little endian `f32` value, little endian `u16` count.
    Runs(Box<[u8]>),
    /// Verbatim, for a brick the run table would make BIGGER.
    ///
    /// **A run is six bytes and a voxel is four**, so a brick where no two
    /// neighbours share a value encodes to 1.5x its own size. Real geometry
    /// never does that -- 86.8% of voxels are saturated -- but "never on the
    /// data I measured" is not a bound, and an encoder that can lose is one
    /// that will lose on the one model that matters. Whichever is smaller
    /// wins, so this is at worst exactly what it replaced.
    Dense(Voxels),
}

/// Bytes one run occupies: an `f32` and a `u16`, packed.
const RUN_BYTES: usize = 6;

impl StoredBrick {
    /// Encode a live brick for history.
    pub fn encode(brick: &Brick) -> Self {
        let values = match brick {
            Brick::Uniform(value) => return StoredBrick::Uniform(*value),
            Brick::Dense(values) => values,
        };
        let mut runs: Vec<u8> = Vec::with_capacity(1024);
        let mut current = values[0];
        let mut count: u32 = 1;
        // Compared by BITS, not by value: two NaNs that differ in payload are
        // different voxels to a bit for bit restore, and `-0.0 == 0.0` would
        // silently merge two values a later read can tell apart.
        for value in values.iter().skip(1) {
            if value.to_bits() == current.to_bits() && count < u16::MAX as u32 {
                count += 1;
            } else {
                runs.extend_from_slice(&current.to_le_bytes());
                runs.extend_from_slice(&(count as u16).to_le_bytes());
                current = *value;
                count = 1;
            }
        }
        runs.extend_from_slice(&current.to_le_bytes());
        runs.extend_from_slice(&(count as u16).to_le_bytes());
        if runs.len() >= BRICK_VOXELS * size_of::<f32>() {
            return StoredBrick::Dense(values.clone());
        }
        runs.shrink_to_fit();
        tally::copied(|| runs.len());
        StoredBrick::Runs(runs.into_boxed_slice())
    }

    /// Rebuild the live brick this was encoded from, bit for bit.
    pub fn decode(&self) -> Brick {
        let runs = match self {
            StoredBrick::Uniform(value) => return Brick::Uniform(*value),
            StoredBrick::Dense(values) => return Brick::Dense(values.clone()),
            StoredBrick::Runs(runs) => runs,
        };
        // A table that decoded short would leave voxels nobody wrote, which is
        // a corrupted undo rather than a panic anyone can act on. They are
        // `OUTSIDE`, which is what an absent voxel already reads as.
        let mut brick = Brick::dense_filled(OUTSIDE);
        tally::copied(|| brick.heap_bytes());
        let values = brick.open();
        let mut at = 0;
        let (runs, _) = runs.as_chunks::<RUN_BYTES>();
        for run in runs {
            let value = f32::from_le_bytes([run[0], run[1], run[2], run[3]]);
            let count = u16::from_le_bytes([run[4], run[5]]) as usize;
            let end = (at + count).min(BRICK_VOXELS);
            values[at..end].fill(value);
            at += count;
        }
        debug_assert_eq!(at, BRICK_VOXELS, "a run table decoded to the wrong length");
        brick
    }

    /// What this costs the budget that holds it.
    pub fn heap_bytes(&self) -> usize {
        match self {
            StoredBrick::Uniform(_) => 0,
            StoredBrick::Runs(runs) => runs.len(),
            StoredBrick::Dense(_) => BRICK_VOXELS * size_of::<f32>(),
        }
    }
}

impl Brick {
    /// What this brick WOULD cost in history, without encoding it.
    ///
    /// For the planners that have to quote a gesture's undo weight before
    /// running it -- `merge` prices a whole body this way. Counting runs is the
    /// same pass `StoredBrick::encode` makes and allocates nothing, and it has
    /// to be the encoder's own arithmetic rather than a ratio: a 4.39x average
    /// applied to a brick that happens to be all shell would under-quote it,
    /// and the budget it is quoting against is the one that decides whether the
    /// gesture is offered at all.
    pub fn encoded_bytes(&self) -> usize {
        let values = match self {
            Brick::Uniform(_) => return 0,
            Brick::Dense(values) => values,
        };
        let mut runs = 1usize;
        let mut count: u32 = 1;
        let mut current = values[0];
        for value in values.iter().skip(1) {
            if value.to_bits() == current.to_bits() && count < u16::MAX as u32 {
                count += 1;
            } else {
                runs += 1;
                current = *value;
                count = 1;
            }
        }
        (runs * RUN_BYTES).min(BRICK_VOXELS * size_of::<f32>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brick_containing_handles_negative_voxels() {
        assert_eq!(BrickCoord::containing(IVec3::new(0, 0, 0)), BrickCoord::new(0, 0, 0));
        assert_eq!(BrickCoord::containing(IVec3::new(31, 0, 0)), BrickCoord::new(0, 0, 0));
        assert_eq!(BrickCoord::containing(IVec3::new(32, 0, 0)), BrickCoord::new(1, 0, 0));
        // The case truncating division gets wrong.
        assert_eq!(BrickCoord::containing(IVec3::new(-1, 0, 0)), BrickCoord::new(-1, 0, 0));
        assert_eq!(BrickCoord::containing(IVec3::new(-32, 0, 0)), BrickCoord::new(-1, 0, 0));
        assert_eq!(BrickCoord::containing(IVec3::new(-33, 0, 0)), BrickCoord::new(-2, 0, 0));
    }

    #[test]
    fn brick_origin_round_trips_through_containing() {
        for c in [BrickCoord::new(0, 0, 0), BrickCoord::new(3, -2, 7), BrickCoord::new(-4, -4, -4)]
        {
            assert_eq!(BrickCoord::containing(c.origin()), c);
            assert_eq!(BrickCoord::containing(c.max_voxel()), c);
        }
    }

    #[test]
    fn uniform_bricks_cost_no_heap() {
        assert_eq!(Brick::Uniform(OUTSIDE).heap_bytes(), 0);
        assert_eq!(Brick::dense_filled(0.0).heap_bytes(), 128 * 1024);
    }

    #[test]
    fn make_dense_preserves_the_tile_value() {
        let mut brick = Brick::Uniform(INSIDE);
        let data = brick.make_dense();
        assert!(data.iter().all(|v| *v == INSIDE));
    }

    /// Where a dense brick's voxels are.
    fn place(brick: &Brick) -> *const f32 {
        match brick {
            Brick::Dense(values) => values.as_ptr(),
            Brick::Uniform(_) => panic!("a tile has no voxels"),
        }
    }

    #[test]
    fn a_shared_brick_is_copied_by_the_first_write_and_no_later_one() {
        let kept = Brick::dense_filled(0.5);
        let mut written = kept.clone();
        assert_eq!(place(&written), place(&kept), "a clone copied the voxels");

        written.make_dense()[7] = -0.5;
        assert_eq!(kept.get(7, 0, 0), 0.5, "the write reached the other brick");
        let own = place(&written);
        assert_ne!(own, place(&kept));

        written.make_dense()[8] = -0.5;
        assert_eq!(place(&written), own, "voxels nobody shares were copied again");
    }

    /// What the record of a stroke costs is one copy a brick, and a brick
    /// nobody shares stays where it is.
    #[test]
    fn a_record_leaves_the_voxels_where_they_are_unless_they_are_shared() {
        let mut brick = Brick::dense_filled(0.5);
        let at = place(&brick);
        let prior = brick.before_a_write();
        brick.make_dense()[7] = -0.5;
        assert_eq!(place(&brick), at, "the write moved the brick");
        assert_eq!(prior.get(7, 0, 0), 0.5, "the write reached the record");

        let other = brick.clone();
        let prior = brick.before_a_write();
        assert_eq!(place(&prior), at, "a shared brick was copied for the record");
        brick.make_dense()[7] = 0.25;
        assert_eq!(place(&other), at);
        assert_eq!(prior.get(7, 0, 0), -0.5, "the write reached the record");
    }

    /// History keeps a brick that does not compress by sharing it too, and
    /// both ways round.
    #[test]
    fn a_stored_brick_shares_the_voxels_it_cannot_compress() {
        let mut brick = Brick::dense_filled(0.0);
        for (index, value) in brick.make_dense().iter_mut().enumerate() {
            *value = index as f32;
        }
        let stored = StoredBrick::encode(&brick);
        let StoredBrick::Dense(values) = &stored else { panic!("it was compressed") };
        assert_eq!(values.as_ptr(), place(&brick));
        assert_eq!(place(&stored.decode()), place(&brick));
    }
}
