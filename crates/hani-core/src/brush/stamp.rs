// SPDX-License-Identifier: AGPL-3.0-only

//! Pressing a stamp into the surface: one image, placed with one drag.
//!
//! A stroke lays hundreds of stamps and each moves the surface by no more
//! than a voxel ([`super::MAX_STAMP_VOXELS`]), because they overlap and what
//! each one does compounds. A rivet is not a stroke. It is one image, as
//! tall as it is, put down once: press where it goes, drag to size it and
//! turn it, let go.
//!
//! That is a gesture, on the terms [`super::MoveStroke`] sets out for Move
//! and for the same reason: every pointer event of the drag has to be worked
//! out from the surface as it was when the button went down, not from what
//! the event before left behind, or the stamp would be pressed in again at
//! every size it passed through on the way.
//!
//! # What one event does
//!
//! The field under the stamp was copied when it was first needed. Every
//! voxel of that box is then rewritten from the copy:
//!
//! ```text
//! new(p) = locked(p - normal * height * alpha(u, v))
//! ```
//!
//! where `u, v` are where `p` is across the stamp's square. Reading the field
//! from `height` further in along the normal brings the inside out by that
//! much, so the surface under a texel of height 1 rises by the whole
//! `height`, and where the alpha is 0 the voxel is read from itself and is
//! exactly what it was. A negative height reads from further out and
//! engraves.
//!
//! Outside the stamp every voxel of the box is put back to the copy, which
//! is what lets the stamp shrink again as the drag comes back.
//!
//! # Only the near side moves
//!
//! Read as written, that formula shifts the whole column under a texel, all
//! the way through the model: a rivet pressed onto a breastplate would raise
//! the outside and dent the inside by the same amount. So the shift is
//! whole only near the surface and fades to nothing with depth:
//!
//! ```text
//! new(p) = locked(p - normal * height * alpha(u, v) * near(depth of p))
//! ```
//!
//! `near` is 1 from above the surface down to a band's depth under it (or
//! under the floor of an engraving), so the surface and the band that
//! carries it move rigidly and exactly. Below that it falls in a straight
//! line to 0 over twice the stamp's height, and everything deeper is not
//! touched at all. Twice, because the material in that stretch is being
//! squeezed or stretched to make up the difference, and a fade any shorter
//! than the height itself would fold it over.
//!
//! A wall thinner than that depth still feels the stamp on its far side,
//! less the thinner the stamp. There is no warp that raises one face of a
//! sheet and leaves the other alone when the sheet is thinner than the
//! rivet is tall; the material has to come from somewhere.
//!
//! # What this does to the field, said plainly
//!
//! It is a warp, so every value written is one the field already held and
//! the band stays a band. It is not an isometry. Up the side of a rivet the
//! field's gradient is steeper than one, as it is after a Move, and a stamp
//! with a vertical side leaves a step of the full band across one voxel
//! there. The surface is where it should be and meshes cleanly; a brush
//! dragged over the side afterwards meets distances that overstate
//! themselves, until [`crate::redistance`] is run.
//!
//! # Mirrors
//!
//! Each twin has its own copy, taken before anything was written. Where two
//! twins' boxes overlap, near a mirror plane, both ask every twin how far
//! its stamp shifts the voxel and both take the furthest, so they agree and
//! the order they are written in does not show. How far, and not how high the
//! picture is there: a voxel deep under one twin's face is not that twin's,
//! which shifts nothing so deep (issue 291). And a twin moves nothing outside
//! its own box, as a stamp with no mirror does not: over the other's box it
//! had no copy to read from, and wrote the rim of its own there, which put a
//! hole in a wall across a gap (issue 690).
//!
//! Two twins on faces that look apart, or at each other over a gap, are over
//! each other's voxels all through ([`BACK_TO_BACK`]). There the nearer face
//! has the voxel, and a stamp reads no further in than the middle between the
//! two ([`room_beside`]): a wall thinner than the stamp is tall rises on both
//! sides and stays one wall. On faces that bend from one another two pictures
//! can be as high over a voxel as each other ([`ALIKE`]), and there too the
//! nearer face has it: taken by which twin came first, one side of a ridge was
//! pressed and the other not.
//!
//! # What a press passes over
//!
//! The box is a cube round the stamp, big enough for it whichever way it
//! faces, and a press used to make every brick of it dense and visit every
//! voxel. Almost none of them can change (issue 279: of the 1331 bricks in
//! the box of a stamp 62 voxels in radius on a ball, 34 did, and the press
//! took 210 ms). A brick is passed over, neither read, made dense, kept for
//! undo nor written, when every voxel of it would be written with the value
//! it holds:
//!
//! - **It is not under the stamp**, or deeper than it reaches: off the
//!   square the image is nothing, and below the fade so is the shift. Asked
//!   of the brick's own corners against the square and the depth, a voxel
//!   wider than it is. Asked of each twin for its own box alone: a brick
//!   under another's is in that one's box, and is visited for it there.
//! - **Or it held one value throughout when the copy was taken, and so did
//!   every brick a read from it can land in.** A voxel is written with the
//!   copy read at most a stamp's height away, and between samples that are
//!   all one value that is the value.
//!
//! Above the stamp there is no such limit as below it: everything over the
//! image is carried up with it, so a brick there is passed over only by
//! the second rule.
//!
//! **And a brick the last press of the same gesture could change is
//! visited by this one**, whatever this one makes of it: that is what puts
//! it back as the drag shrinks or turns away from it. So every brick not
//! visited holds what the copy holds, press after press, which is what
//! passing over it relies on.
//!
//! **Within a brick that is visited, the voxels under no stamp are passed
//! over too**, a line of the brick at a time ([`Prism::along_line`]): the
//! ones under neither this press's stamps nor the last's. A brick with the
//! surface in it is mostly beside the stamp, not under it.
//!
//! **And with no mirror the copy is of what the stamp can reach and not of
//! the box**: round the square however it is turned about its normal, from
//! where the shift ends below it to the top of the box ([`swept`]). Nothing
//! outside that is read, since nothing outside it is visited. With a mirror
//! the copies are of the boxes.
//!
//! **And a stamp that is set down and not dragged** ([`StampGesture::press_once`],
//! what a row lays) has a copy that is no larger than it needs, and of no more
//! than what it will visit and the reads from there, since no other press comes
//! to read the rest.
//!
//! The same field and the same undo entry as visiting every voxel of every
//! brick from copies of the whole boxes, to the bit:
//! the tests on `drags_both_ways` and the property test beside them.

use contracts::debug_ensures;
use glam::{IVec3, Vec3};

use super::alpha::Alpha;
use super::{Flip, Skipping, Symmetry, Writable};
use crate::brick::{BRICK_DIM, BrickCoord, NARROW_BAND};
use crate::paint::field::bricks_between;
use crate::region::FieldRegion;
use crate::volume::{BrickPreview, BrickVerdict, Volume};

/// The most voxels along one side of the box a stamp may lock.
///
/// A copy is a cube of this side, four bytes a voxel, and there is one for
/// each mirror: 320 is 131 MB at worst for one. A stamp wanting more than
/// that is refused with the field put back, which takes the stamp away:
/// what sizes a stamp by a drag holds it at [`largest_radius`], so that it
/// is not.
pub const MAX_STAMP_SIDE: i32 = 320;

/// How much bigger than it needs a copy is taken, so that a drag growing a
/// pixel at a time does not copy the field again at every pixel. The box a
/// press writes grows with it, so a stamp set down once has it too: over the
/// image, the box is all that says how far up a surface facing it is moved.
const GROWTH: f32 = 1.25;

/// Where a stamp goes and how big it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// The middle of the stamp, on the surface, in world space.
    pub centre: Vec3,
    /// The surface's outward normal there. The stamp is pressed along it.
    pub normal: Vec3,
    /// Which way the top of the image points, in world space. Only its part
    /// along the surface counts. With none, any direction across the
    /// surface is taken, and the same one each time.
    pub up: Vec3,
    /// Half the side of the stamp's square, in world units.
    pub radius: f32,
    /// How far a texel of height 1 raises the surface, in world units.
    /// Negative engraves.
    pub height: f32,
}

/// Why a stamp was not pressed. The field is as it was before the gesture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StampError {
    /// The stamp is too big to lock: see [`MAX_STAMP_SIDE`].
    TooBig,
    /// The placement has no size, no direction to press in, or a number that
    /// is not one.
    Degenerate,
}

/// One stamp or one mirror of it: its frame, and its copy of the field.
#[derive(Debug, Default)]
struct Twin {
    centre: Vec3,
    normal: Vec3,
    right: Vec3,
    up: Vec3,
    /// The inclusive voxel box that is rewritten, which is the box the copy
    /// was taken for.
    lo: IVec3,
    hi: IVec3,
    locked: FieldRegion,
    /// The box `locked` is a copy of, less the voxel more on every side.
    copied: (IVec3, IVec3),
    /// Which bricks the copy covers held one value throughout when it was
    /// taken.
    fills: Fills,
    /// For each brick of the box (see [`Twin::slot`]), whether the last
    /// press of this gesture could change it, so that it may not hold what
    /// the copy does; and the same of the press being made.
    reached: Vec<bool>,
    reaching: Vec<bool>,
}

impl Twin {
    /// The lowest brick of the box, and how many bricks it is each way.
    fn bricks(&self) -> (IVec3, IVec3) {
        let min = BrickCoord::containing(self.lo).0;
        (min, BrickCoord::containing(self.hi).0 - min + IVec3::ONE)
    }

    /// Where a brick of the box is in `reached` and `reaching`: X fastest
    /// from the lowest.
    fn slot(&self, coord: BrickCoord) -> usize {
        let (min, size) = self.bricks();
        let local = coord.0 - min;
        debug_assert!(
            local.cmpge(IVec3::ZERO).all() && local.cmplt(size).all(),
            "a brick outside the stamp's box"
        );
        (local.x + local.y * size.x + local.z * size.x * size.y) as usize
    }

    /// The part of a brick that is inside the box, as an edit of the box
    /// is shown it ([`BrickPreview`]).
    fn part_of(&self, coord: BrickCoord) -> (IVec3, IVec3) {
        (self.lo.max(coord.origin()), self.hi.min(coord.max_voxel()))
    }

    /// Whether a voxel is in this twin's box: what its stamp may move.
    fn has(&self, voxel: IVec3) -> bool {
        voxel.cmpge(self.lo).all() && voxel.cmple(self.hi).all()
    }

    /// Whether this twin's press could change a voxel of the inclusive range
    /// `lo` to `hi`, a brick's part of its box. `false` is a promise that it
    /// would write every voxel of it with the value the copy holds for it.
    /// What another twin moves there is in that one's box too, and is asked
    /// of it there. See the module documentation.
    fn reaches(&self, lo: IVec3, hi: IVec3, press: &Press) -> bool {
        let prism = self.prism(press);
        if !prism.over(lo, hi, press.voxel_size) {
            return false;
        }
        // Where a read from the range can land: from a voxel under the stamp,
        // a height away, and the voxels either side of that.
        let (least, most) = swept(&prism, lo, hi, press.voxel_size);
        let pad = IVec3::splat(press.reads);
        let (read_lo, read_hi) = (least - pad, most + pad);
        // A brick the copy has none of holds no value it knows (`Fills::at`),
        // so one that reads there is visited.
        match self.fills.at(BrickCoord::containing(lo).0) {
            Some(value) => !self.fills.all_hold(read_lo, read_hi, value),
            None => true,
        }
    }

    /// How far along this twin's normal `position` is from its face, if it is
    /// over the square of the stamp.
    fn along_if_over(&self, position: Vec3, radius: f32) -> Option<f32> {
        let offset = position - self.centre;
        let over = offset.dot(self.right).abs() <= radius && offset.dot(self.up).abs() <= radius;
        over.then(|| offset.dot(self.normal))
    }

    /// Where this twin's stamp is, for `press`.
    fn prism(&self, press: &Press) -> Prism {
        Prism {
            centre: self.centre,
            right: self.right,
            up: self.up,
            normal: self.normal,
            radius: press.radius,
            depth: press.depth,
        }
    }

    /// Work out, for each brick of the box, whether `press` could change
    /// it, into `out`.
    fn reaching_into(&self, press: &Press, out: &mut Vec<bool>) {
        let (min, size) = self.bricks();
        out.clear();
        for z in 0..size.z {
            for y in 0..size.y {
                for x in 0..size.x {
                    let (lo, hi) = self.part_of(BrickCoord(min + IVec3::new(x, y, z)));
                    out.push(self.reaches(lo, hi, press));
                }
            }
        }
    }
}

/// What of a press says which bricks it can change.
#[derive(Debug, Clone, Copy)]
struct Press {
    /// Half the side of the stamp's square, in world units.
    radius: f32,
    /// How far below the surface it was pressed on a stamp shifts anything,
    /// in world units: where [`near`] comes to nothing.
    depth: f32,
    /// How many voxels from the one it writes a press reads: its height,
    /// and the voxels either side of where that lands.
    reads: i32,
    voxel_size: f32,
}

/// Everything under one stamp: the square of its image, carried up along
/// its normal without end and down to where its shift comes to nothing.
/// Outside it a press writes a voxel with what the copy holds for it.
#[derive(Debug, Clone, Copy)]
struct Prism {
    centre: Vec3,
    right: Vec3,
    up: Vec3,
    normal: Vec3,
    radius: f32,
    depth: f32,
}

impl Prism {
    /// Whether any voxel of the inclusive range `lo` to `hi` may be under
    /// the stamp. `false` is a promise that none is.
    fn over(&self, lo: IVec3, hi: IVec3, voxel_size: f32) -> bool {
        let middle = (lo + hi).as_vec3() * (0.5 * voxel_size);
        // A voxel more each way than the range is, so that this bounds what
        // is asked of each voxel and does not race the last bit of its
        // rounding.
        let half = (hi - lo).as_vec3() * (0.5 * voxel_size) + Vec3::splat(voxel_size);
        let offset = middle - self.centre;
        let spread = |axis: Vec3| half.dot(axis.abs());
        offset.dot(self.right).abs() - spread(self.right) < self.radius
            && offset.dot(self.up).abs() - spread(self.up) < self.radius
            && offset.dot(self.normal) + spread(self.normal) > -self.depth
    }

    /// Which of the 32 voxels along X from `first` may be under the stamp,
    /// a bit each from the lowest. A bit clear is a promise that the voxel
    /// is not, and the stamp is taken a voxel wider and deeper than it is
    /// so that the promise does not hang on the last bit of a rounding.
    fn along_line(&self, first: IVec3, voxel_size: f32) -> u32 {
        let offset = first.as_vec3() * voxel_size - self.centre;
        // The voxels `x` of the line, as numbers, between which the stamp
        // lies: each of its three bounds is a straight line in `x`.
        let (mut from, mut to) = (0.0_f32, (BRICK_DIM - 1) as f32);
        let mut between = |at: f32, rate: f32, least: f32, most: f32| {
            if rate == 0.0 {
                if at <= least || at >= most {
                    to = -1.0;
                }
                return;
            }
            let (one, other) = ((least - at) / rate, (most - at) / rate);
            from = from.max(one.min(other));
            to = to.min(one.max(other));
        };
        let wide = self.radius + voxel_size;
        between(offset.dot(self.right), self.right.x * voxel_size, -wide, wide);
        between(offset.dot(self.up), self.up.x * voxel_size, -wide, wide);
        between(
            offset.dot(self.normal),
            self.normal.x * voxel_size,
            -self.depth - voxel_size,
            f32::INFINITY,
        );
        // Outward to whole voxels. Not a number is no bound at all.
        if from.is_nan() || to.is_nan() {
            return u32::MAX;
        }
        let (from, to) = (from.floor().max(0.0), to.ceil().min((BRICK_DIM - 1) as f32));
        if from > to {
            return 0;
        }
        let (from, to) = (from as u32, to as u32);
        (u32::MAX >> (31 - (to - from))) << from
    }
}

/// Mark, in the lines of bits an edit is asked which voxels of a brick it
/// would leave as they are ([`Volume::edit_voxels_leaving`]), every voxel
/// of the brick at `coord` under none of `stamps`.
fn leave_what_no_stamp_is_over(
    stamps: &[Prism],
    coord: BrickCoord,
    lines: &mut [u32; BRICK_DIM * BRICK_DIM],
    voxel_size: f32,
) {
    // The stamps that come near this brick at all: mostly one.
    const MOST: usize = 16;
    let mut near = [0_usize; MOST];
    let mut count = 0;
    let (lo, hi) = (coord.origin(), coord.max_voxel());
    for (index, stamp) in stamps.iter().enumerate() {
        if stamp.over(lo, hi, voxel_size) {
            if count == MOST {
                // More than are worth a line each: every voxel is visited.
                return;
            }
            near[count] = index;
            count += 1;
        }
    }
    for z in 0..BRICK_DIM {
        for y in 0..BRICK_DIM {
            let first = lo + IVec3::new(0, y as i32, z as i32);
            let mut under = 0_u32;
            for index in &near[..count] {
                under |= stamps[*index].along_line(first, voxel_size);
            }
            lines[y + z * BRICK_DIM] = !under;
        }
    }
}

/// The voxel box round everything a stamp can be over inside the inclusive
/// box `lo` to `hi`, however it is turned about its normal: the corners of
/// its square swept round, from `depth` below its middle up to where the
/// box ends, and a voxel more ([`Prism::along_line`] takes the stamp a
/// voxel wider and deeper than it is). Clipped to the box.
///
/// A point under the stamp is its middle and so much along each of its
/// three axes, and across the normal that is at most the square's corner
/// away, of which the share along a world axis is what of that axis is not
/// the normal's.
fn swept(prism: &Prism, lo: IVec3, hi: IVec3, voxel_size: f32) -> (IVec3, IVec3) {
    let corner = (prism.radius + voxel_size) * std::f32::consts::SQRT_2;
    let (box_lo, box_hi) = (lo.as_vec3() * voxel_size, hi.as_vec3() * voxel_size);
    // How far up the normal the box goes from the stamp's middle.
    let top = ((box_lo + box_hi) * 0.5 - prism.centre).dot(prism.normal)
        + ((box_hi - box_lo) * 0.5).dot(prism.normal.abs());
    let down = -prism.depth - voxel_size;
    let up = top.max(down);
    let across = (Vec3::ONE - prism.normal * prism.normal).max(Vec3::ZERO).map(f32::sqrt) * corner;
    let (one, other) = (prism.normal * down, prism.normal * up);
    let least = prism.centre + one.min(other) - across - Vec3::splat(voxel_size);
    let most = prism.centre + one.max(other) + across + Vec3::splat(voxel_size);
    let least = (least / voxel_size).floor().as_ivec3().max(lo);
    let most = (most / voxel_size).ceil().as_ivec3().min(hi);
    // A stamp that misses its own box is no stamp: the middle of it then.
    if least.cmpgt(most).any() { (lo, lo) } else { (least, most) }
}

/// Which bricks of a copy of the field held one value throughout when it
/// was taken.
///
/// A press reads the copy and not the volume, so whether a brick can
/// change is a question about the copy, asked the way
/// [`Volume::edit_voxels_where`] asks it of the volume. Asked once a copy,
/// not once a press.
#[derive(Debug, Default)]
struct Fills {
    /// The lowest brick of the grid, and how many bricks it is each way.
    min: IVec3,
    size: IVec3,
    /// `Some(v)` for a brick that held `v` throughout, X fastest from
    /// `min`.
    fills: Vec<Option<f32>>,
}

impl Fills {
    /// Ask of every brick the inclusive voxel box `lo` to `hi` touches.
    /// Reuses the last copy's storage.
    fn build(&mut self, volume: &Volume, lo: IVec3, hi: IVec3) {
        self.min = BrickCoord::containing(lo).0;
        self.size = BrickCoord::containing(hi).0 - self.min + IVec3::ONE;
        self.fills.clear();
        for z in 0..self.size.z {
            for y in 0..self.size.y {
                for x in 0..self.size.x {
                    let coord = BrickCoord(self.min + IVec3::new(x, y, z));
                    self.fills.push(volume.brick_fill(coord));
                }
            }
        }
    }

    /// The one value a brick held, or nothing for one with detail in it or
    /// one the grid does not cover.
    fn at(&self, brick: IVec3) -> Option<f32> {
        let local = brick - self.min;
        if local.cmplt(IVec3::ZERO).any() || local.cmpge(self.size).any() {
            return None;
        }
        self.fills[(local.x + local.y * self.size.x + local.z * self.size.x * self.size.y) as usize]
    }

    /// Whether every brick the inclusive voxel box `lo` to `hi` touches
    /// held `value` throughout.
    fn all_hold(&self, lo: IVec3, hi: IVec3, value: f32) -> bool {
        let (from, to) = (BrickCoord::containing(lo).0, BrickCoord::containing(hi).0);
        for z in from.z..=to.z {
            for y in from.y..=to.y {
                for x in from.x..=to.x {
                    if self.at(IVec3::new(x, y, z)) != Some(value) {
                        return false;
                    }
                }
            }
        }
        true
    }
}

/// How much of a stamp's shift a point takes, by how far along the normal
/// it is from the surface the stamp was pressed on: `along` and everything
/// else in world units, positive outward.
///
/// 1 down to `band` below the surface, or below the floor of an engraving
/// when `height` is negative; then a straight line to 0 over twice the
/// height and a voxel. See the module documentation.
fn near(along: f32, height: f32, band: f32, voxel_size: f32) -> f32 {
    let whole_down_to = -band - (-height).max(0.0);
    let fade = 2.0 * height.abs() + voxel_size;
    ((along - whole_down_to) / fade + 1.0).clamp(0.0, 1.0)
}

/// Two twins whose normals' product is under this are on faces that look apart
/// or at each other, a body or a gap between them, and not on one surface that
/// bends. Those of three copies round an axis, 120 degrees from one another,
/// are: a product of -0.5, and this is clear of it.
const BACK_TO_BACK: f32 = -0.49;

/// Two shifts no further apart than this share of the stamp's height are one:
/// the twin whose face the voxel is nearer has it.
const ALIKE: f32 = 1.0e-3;

/// How far a stamp may shift a point that is `along` its own normal from its
/// face and `theirs` along the other's, that of a twin back to back with it.
///
/// Nothing where the point is nearer the other's face, which has it. On its
/// own side of a body between the two, no further than the middle: past that
/// it would read the other face and what is beyond it, and the wall would come
/// apart in two. An engraving reads outward and a gap is read from its own
/// side, so neither is held.
fn room_beside(along: f32, theirs: f32, height: f32) -> f32 {
    if along.abs() > theirs.abs() {
        0.0
    } else if height > 0.0 && along + theirs < 0.0 {
        (along - theirs) * 0.5
    } else {
        f32::INFINITY
    }
}

/// A stamp being placed.
#[derive(Debug, Default)]
pub struct StampGesture {
    /// Kept allocated across gestures. Only `twins[..count]` is in use.
    twins: Vec<Twin>,
    count: usize,
    active: bool,
    /// Whether one press is all of the gesture, so that its copies are of what
    /// that press reads and no more.
    once: bool,
    /// The tallest stamp the copies in hand can serve. A read lands up to a
    /// stamp's height from the voxel it is for, so a copy padded for one
    /// height is not good for a taller stamp even inside the same box.
    lift_covered: f32,
    /// Working space for which bricks a press reaches, kept between
    /// presses.
    reaching: Vec<bool>,
    /// Where every twin's stamp is for the press being made, and after
    /// those where each was for the last press of this gesture: outside all
    /// of them the field holds what the copies hold.
    stamps: Vec<Prism>,
    /// How many of `stamps` are the last press's.
    last: usize,
    /// Whether the copies in hand are of what the stamp can reach and not
    /// of the whole box. See the module documentation.
    narrow: bool,
}

impl StampGesture {
    pub fn new() -> Self {
        Self::default()
    }

    /// True from [`StampGesture::begin`] to [`StampGesture::end`].
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Start a gesture. Nothing is copied until there is a stamp to press.
    pub fn begin(&mut self) {
        self.count = 0;
        self.active = true;
    }

    /// Finish, leaving the field as the last [`StampGesture::apply`] left
    /// it. The storage is kept for the next gesture.
    pub fn end(&mut self) {
        self.count = 0;
        self.active = false;
        self.once = false;
    }

    /// A whole gesture of one press: a stamp of a row, which is set down as it
    /// is and never dragged. What it presses is what [`StampGesture::apply`]
    /// does, in the same box, and it copies no more of the field than it reads.
    pub fn press_once(
        &mut self,
        volume: Writable<'_>,
        alpha: &Alpha,
        placement: &Placement,
        symmetry: Symmetry,
        mirror_centre: Vec3,
    ) -> Result<(), StampError> {
        debug_assert!(!self.active, "a stamp set down once in the middle of a gesture");
        self.begin();
        self.once = true;
        let pressed = self.apply(volume, alpha, placement, symmetry, mirror_centre);
        self.end();
        pressed
    }

    /// Give the gesture up: the field is put back as it was, and the
    /// gesture is over.
    pub fn cancel(&mut self, mut volume: Writable<'_>) {
        self.put_back(&mut volume, Skipping::On);
        self.end();
    }

    /// Write every twin's copy back over its box: over the bricks of it
    /// the last press could change, which are the ones that may not hold
    /// the copy already.
    fn put_back(&mut self, volume: &mut Volume, skipping: Skipping) {
        let voxel_size = volume.voxel_size();
        // The stamps of the last press are the last of `stamps` between
        // presses: see `apply_where`.
        let last = &self.stamps[self.stamps.len() - self.last..];
        for twin in &mut self.twins[..self.count] {
            let (locked, own) = (&twin.locked, &*twin);
            if skipping == Skipping::Off {
                volume.edit_voxels_where(
                    twin.lo,
                    twin.hi,
                    0,
                    false,
                    crate::Settled::NONE,
                    |_| BrickVerdict::Whole,
                    |voxel, _, _, _| locked.get(voxel),
                );
            } else {
                volume.edit_voxels_leaving(
                    twin.lo,
                    twin.hi,
                    false,
                    |preview: &BrickPreview| {
                        if own.reached[own.slot(preview.coord)] {
                            BrickVerdict::Whole
                        } else {
                            BrickVerdict::Skip
                        }
                    },
                    |coord, _, lines| leave_what_no_stamp_is_over(last, coord, lines, voxel_size),
                    |voxel, _, _, _| locked.get(voxel),
                );
            }
            twin.reached.fill(false);
        }
        self.stamps.clear();
        self.last = 0;
    }

    /// Press `alpha` into the field at `placement`, and at its mirrors,
    /// replacing whatever this gesture pressed before.
    ///
    /// On an error the field is as it was before the gesture began, and the
    /// gesture is still active: a drag that has gone too far can come back.
    ///
    /// The field comes through the door ([`BrushScratch::settle`]), so no
    /// frame of Smooth is left to finish over what this presses.
    ///
    /// [`BrushScratch::settle`]: super::BrushScratch::settle
    pub fn apply(
        &mut self,
        volume: Writable<'_>,
        alpha: &Alpha,
        placement: &Placement,
        symmetry: Symmetry,
        mirror_centre: Vec3,
    ) -> Result<(), StampError> {
        self.apply_where(volume, alpha, placement, symmetry, mirror_centre, Skipping::On)
    }

    /// [`StampGesture::apply`], with the option of visiting every brick of
    /// the box whether the press can change it or not.
    ///
    /// The two are the same field and the same undo entry, and a test holds
    /// them to it. Nothing outside the tests asks for [`Skipping::Off`].
    fn apply_where(
        &mut self,
        mut volume: Writable<'_>,
        alpha: &Alpha,
        placement: &Placement,
        symmetry: Symmetry,
        mirror_centre: Vec3,
        skipping: Skipping,
    ) -> Result<(), StampError> {
        let volume: &mut Volume = &mut volume;
        debug_assert!(self.active, "a stamp applied outside a gesture");
        debug_assert!(!self.once || self.count == 0, "a second press of a gesture of one");
        let voxel_size = volume.voxel_size();
        let Some(frame) = Frame::of(placement) else {
            self.put_back(volume, skipping);
            self.count = 0;
            return Err(StampError::Degenerate);
        };

        // The stamp and each of its mirrors.
        let frames: Vec<Frame> = symmetry
            .twins(mirror_centre)
            .iter()
            .enumerate()
            .map(|(index, flip)| if index == 0 { frame } else { frame.flipped(*flip) })
            .collect();

        let lift = placement.height.abs();
        let band = (NARROW_BAND + 1.0) * voxel_size;
        let reach = reach_of(placement.radius, lift, voxel_size);
        let boxes: Vec<(IVec3, IVec3)> = frames
            .iter()
            .map(|frame| {
                volume.voxel_bounds(
                    frame.centre - Vec3::splat(reach),
                    frame.centre + Vec3::splat(reach),
                )
            })
            .collect();

        let press = Press {
            radius: placement.radius,
            depth: depth_of(placement.height, voxel_size),
            reads: reads_of(lift, voxel_size),
            voxel_size,
        };
        let prism_of = |frame: &Frame, grown: f32| Prism {
            centre: frame.centre,
            right: frame.right,
            up: frame.up,
            normal: frame.normal,
            radius: press.radius * grown,
            depth: press.depth * grown,
        };
        // The copies in hand are good while there are as many as there are
        // twins and each still covers what its twin needs: its box, and
        // where a copy is only of what the stamp can reach, that.
        let covered = self.count == frames.len()
            && lift <= self.lift_covered
            && self.twins[..self.count].iter().zip(&boxes).zip(&frames).all(
                |((twin, (lo, hi)), frame)| {
                    let boxed = twin.lo.cmple(*lo).all() && twin.hi.cmpge(*hi).all();
                    if !boxed || !self.narrow {
                        return boxed;
                    }
                    let (least, most) = swept(&prism_of(frame, 1.0), twin.lo, twin.hi, voxel_size);
                    let (stored_lo, stored_hi) = twin.locked.bounds();
                    (least - IVec3::splat(press.reads)).cmpge(stored_lo).all()
                        && (most + IVec3::splat(press.reads)).cmple(stored_hi).all()
                },
            );
        if !covered {
            // Back to the surface as it was, and copy it again, larger.
            self.put_back(volume, skipping);
            self.count = 0;
            let centres: Vec<Vec3> = frames.iter().map(|frame| frame.centre).collect();
            let locks = Locks::of(volume, &centres, &boxes, reach, lift)?;
            while self.twins.len() < frames.len() {
                self.twins.push(Twin::default());
            }
            self.lift_covered = locks.lift_covered;
            // With no mirror, a copy of what the stamp can reach, grown as
            // the box is for a drag that grows. See the module
            // documentation.
            self.narrow = skipping == Skipping::On && frames.len() == 1;
            for ((twin, (lo, hi)), frame) in self.twins.iter_mut().zip(&locks.boxes).zip(&frames) {
                twin.lo = *lo;
                twin.hi = *hi;
                let (least, most) = if self.narrow {
                    swept(&prism_of(frame, GROWTH), *lo, *hi, voxel_size)
                } else {
                    (*lo, *hi)
                };
                let (least, most) = (least - locks.pad, most + locks.pad);
                if !self.once {
                    volume.snapshot(least, most, &mut twin.locked);
                }
                // What the copy holds, brick by brick, and nothing of the
                // box changed yet: the volume is the copy.
                twin.fills.build(volume, least, most);
                twin.copied = (least, most);
                let (_, size) = twin.bricks();
                twin.reached.clear();
                twin.reached.resize(size.element_product() as usize, false);
            }
            self.count = frames.len();
        }
        for (twin, frame) in self.twins[..self.count].iter_mut().zip(&frames) {
            twin.centre = frame.centre;
            twin.normal = frame.normal;
            twin.right = frame.right;
            twin.up = frame.up;
        }

        // Where the stamps are, before those of the last press. See the
        // module documentation.
        let last = self.stamps.len() - self.last..self.stamps.len();
        self.stamps.drain(..last.start);
        debug_assert_eq!(self.stamps.len(), self.last);
        let now = frames.len();
        self.stamps.splice(0..0, frames.iter().map(|frame| prism_of(frame, 1.0)));

        // Which bricks of each twin's box this press can change.
        let mut reaching = std::mem::take(&mut self.reaching);
        for index in 0..self.count {
            self.twins[index].reaching_into(&press, &mut reaching);
            std::mem::swap(&mut self.twins[index].reaching, &mut reaching);
        }
        self.reaching = reaching;

        if self.once {
            // The copies, now that it is known what will be visited. A voxel
            // in two twins' boxes may be moved by either, whichever's edit it
            // is, so each copy has what of its own stamp any of them visits.
            // Past the stamps nothing is read: it is as it was already.
            // As wide as a press may read, and the bricks of every twin, though
            // no case was found that needs either: a brick is visited when
            // anything within a read of it differs, so what is past the
            // visited is of one value on both sides of the border.
            let visited: Vec<BrickCoord> = self.twins[..self.count]
                .iter()
                .flat_map(|twin| {
                    let (min, size) = twin.bricks();
                    let bricks = bricks_between(min, min + size - IVec3::ONE);
                    bricks.filter(|coord| twin.reaching[twin.slot(*coord)])
                })
                .collect();
            for (twin, stamp) in self.twins[..self.count].iter_mut().zip(&self.stamps) {
                let (lo, hi) = swept(stamp, twin.lo, twin.hi, voxel_size);
                let parts = visited
                    .iter()
                    .map(|coord| (lo.max(coord.origin()), hi.min(coord.max_voxel())))
                    .filter(|(from, to)| from.cmple(*to).all());
                let (least, most) = twin.copied;
                volume.snapshot_round(least, most, &mut twin.locked, press.reads, parts);
            }
        }

        let once = self.once;
        let twins = &self.twins[..self.count];
        let stamps = self.stamps.as_slice();
        let (radius, height) = (placement.radius, placement.height);
        // Which twin moves a voxel, and how far: see the module
        // documentation.
        let moved_by = |voxel: IVec3, position: Vec3, free: f32| {
            if free <= 0.0 {
                return None;
            }
            let (mut most, mut nearest) = (0.0_f32, f32::INFINITY);
            let alike = height.abs() * ALIKE;
            let mut by = None;
            for twin in twins.iter().filter(|twin| twin.has(voxel)) {
                let offset = position - twin.centre;
                let level =
                    alpha.sample(offset.dot(twin.right) / radius, offset.dot(twin.up) / radius);
                if level <= 0.0 {
                    continue;
                }
                let along = offset.dot(twin.normal);
                let mut shift = height.abs() * level * near(along, height, band, voxel_size);
                for other in twins {
                    if other.normal.dot(twin.normal) < BACK_TO_BACK
                        && let Some(theirs) = other.along_if_over(position, radius)
                    {
                        shift = shift.min(room_beside(along, theirs, height));
                    }
                }
                let tied = shift > 0.0 && shift >= most - alike && along.abs() < nearest;
                if shift > most + alike || tied {
                    (most, nearest) = (shift, along.abs());
                    by = Some(twin);
                }
            }
            by.map(|twin| (twin, most.copysign(height)))
        };
        for twin in twins {
            let own = &twin.locked;
            let edit = |voxel: IVec3, position: Vec3, value: f32, free: f32| {
                let Some((by, shift)) = moved_by(voxel, position, free) else {
                    // Where the last press may have moved it, put back.
                    return if once { value } else { own.get(voxel) };
                };
                let was = by.locked.get(voxel);
                let from = position - by.normal * shift;
                let target = by.locked.sample(from / voxel_size);
                if free >= 1.0 { target } else { was + (target - was) * free }
            };
            if skipping == Skipping::Off {
                volume.edit_voxels_where(
                    twin.lo,
                    twin.hi,
                    0,
                    true,
                    crate::Settled::NONE,
                    |_| BrickVerdict::Whole,
                    edit,
                );
                continue;
            }
            volume.edit_voxels_leaving(
                twin.lo,
                twin.hi,
                true,
                |preview: &BrickPreview| {
                    // What this press can change, and what the last one
                    // could: that brick is to be put back.
                    let slot = twin.slot(preview.coord);
                    if twin.reaching[slot] || twin.reached[slot] {
                        BrickVerdict::Whole
                    } else {
                        BrickVerdict::Skip
                    }
                },
                // And of those bricks, the voxels under this press's stamps
                // or the last's.
                |coord, _, lines| leave_what_no_stamp_is_over(stamps, coord, lines, voxel_size),
                edit,
            );
        }
        // What this press could change is what the next has to put back.
        for twin in &mut self.twins[..self.count] {
            std::mem::swap(&mut twin.reached, &mut twin.reaching);
        }
        self.stamps.truncate(now);
        self.last = now;
        Ok(())
    }
}

/// How far a stamp `radius` from its middle to its edge and `lift` high
/// reaches from its centre, in world units. Across, to the corner of its
/// square. Along the normal, up to the top of the stamp and its band, and
/// down to where [`near`] reaches nothing: a band, an engraving's depth,
/// and the fade.
fn reach_of(radius: f32, lift: f32, voxel_size: f32) -> f32 {
    let band = (NARROW_BAND + 1.0) * voxel_size;
    radius * std::f32::consts::SQRT_2 + band + 3.0 * lift + voxel_size
}

/// How far below the surface it is pressed on a stamp of `height` shifts
/// anything, in world units: [`near`] is nothing from there down. A band,
/// an engraving's depth, and the fade.
fn depth_of(height: f32, voxel_size: f32) -> f32 {
    let band = (NARROW_BAND + 1.0) * voxel_size;
    band + (-height).max(0.0) + 2.0 * height.abs() + voxel_size
}

/// How many voxels from the one it writes a press `lift` high reads: a
/// read lands up to the height away along the normal, the trilinear tap
/// one voxel past that, and one more for the rounding of an image's level.
/// What a copy is padded by for that height ([`Locks::of`]).
fn reads_of(lift: f32, voxel_size: f32) -> i32 {
    (lift / voxel_size).ceil() as i32 + 2
}

/// What a stamp's copies of the field are to cover: a box for each twin,
/// how far past its box each copy goes, and the tallest stamp those copies
/// serve.
struct Locks {
    boxes: Vec<(IVec3, IVec3)>,
    pad: IVec3,
    lift_covered: f32,
}

impl Locks {
    /// The copies for a stamp that reaches `reach` from each of `centres`
    /// and is `lift` high, `needed` being the least box each wants, or
    /// [`StampError::TooBig`].
    ///
    /// **The whole stamp is refused if any copy is, and the smallest that
    /// would do is the one judged**: the box no wider than the stamp needs
    /// and the copy padded for this height and no taller. The room to grow
    /// is a convenience, taken where there is room for it, and must not be
    /// what makes a stamp too big. How much of it is [`GROWTH`].
    ///
    /// A copy is judged whole, its padding with it. The box alone was
    /// judged, against [`MAX_STAMP_SIDE`], and the padding is a stamp's
    /// height and a quarter more each side: a box of 317 voxels padded by
    /// 46 is 411 a side, 69 million samples where a copy holds 67 million
    /// ([`crate::region::MAX_SAMPLES`]), and asked for that the copy
    /// panics. A stamp as high as it is wide, dragged out through 34.1 to
    /// 34.9 voxels from its middle, was that stamp (arithmetic, and
    /// `a_tall_stamp_under_the_limit_is_pressed`): found reading the
    /// refusal for issue 277.
    fn of(
        volume: &Volume,
        centres: &[Vec3],
        needed: &[(IVec3, IVec3)],
        reach: f32,
        lift: f32,
    ) -> Result<Self, StampError> {
        let voxel_size = volume.voxel_size();
        // A read lands up to the height away along the normal, and the
        // trilinear tap one voxel past that.
        let pad_for = |covered: f32| IVec3::splat(reads_of(covered, voxel_size));
        let holds = |(lo, hi): (IVec3, IVec3), pad: IVec3| {
            let side = (hi.as_i64vec3() - lo.as_i64vec3()).max_element() + 1;
            side <= i64::from(MAX_STAMP_SIDE)
                && FieldRegion::holds(lo.saturating_sub(pad), hi.saturating_add(pad))
        };
        if !needed.iter().all(|needed| holds(*needed, pad_for(lift))) {
            return Err(StampError::TooBig);
        }
        // Padded for a taller stamp than this one where that fits, for the
        // reason the box is grown: a drag growing a pixel at a time.
        let taller = lift * GROWTH;
        let lift_covered =
            if needed.iter().all(|needed| holds(*needed, pad_for(taller))) { taller } else { lift };
        let pad = pad_for(lift_covered);
        let grown = Vec3::splat(reach * GROWTH);
        let boxes = centres
            .iter()
            .zip(needed)
            .map(|(centre, needed)| {
                // The grown box where it fits, the needed one where the
                // growth would take it past a limit.
                let wider = volume.voxel_bounds(*centre - grown, *centre + grown);
                if holds(wider, pad) { wider } else { *needed }
            })
            .collect();
        Ok(Self { boxes, pad, lift_covered })
    }
}

/// The largest a stamp may be dragged out to: the greatest
/// [`Placement::radius`], in world units, at which a stamp whose height is
/// `height_share` of its radius is pressed into a body of `voxel_size`
/// and not refused as [`StampError::TooBig`], wherever it is and whichever
/// way it faces, in every mirror.
///
/// For what sizes a stamp by a drag, to hold it there as the drag goes on
/// past it: refused, the stamp is taken away, and the maintainer saw that
/// (issue 277): "if I draw out the rivet too large ... it doesn't crash
/// but disappears instead."
///
/// Arithmetic, from what [`StampGesture::apply`] asks for, and a little
/// under the true largest. A stamp reaches `radius * (sqrt 2 + 3 * share)`
/// and five voxels from its middle (the corner of its square, three
/// heights, the band and a voxel), its box is twice that and at most three
/// voxels more for the rounding to whole voxels, and the box is to be no
/// more than [`MAX_STAMP_SIDE`]. Its copy is the box and, each side, a
/// height and at most four voxels more, and is to be no more than 406
/// voxels a side, the cube of which is what a copy holds. For a share up
/// to one and a half the box is what binds.
pub fn largest_radius(voxel_size: f32, height_share: f32) -> f32 {
    let share = height_share.abs();
    let band = NARROW_BAND + 2.0;
    let across = std::f32::consts::SQRT_2 + 3.0 * share;
    let by_box = ((MAX_STAMP_SIDE as f32 - 3.0) * 0.5 - band) / across;
    // The side of the largest cube a copy holds, in voxels.
    let cube = (crate::region::MAX_SAMPLES as f64).cbrt().floor() as f32;
    let by_copy = (cube - 3.0 - 8.0 - 2.0 * band) / (2.0 * across + 2.0 * share);
    // A thousandth under, for the arithmetic of the placement itself.
    by_box.min(by_copy) * voxel_size * 0.999
}

/// A stamp's own axes.
#[derive(Debug, Clone, Copy)]
struct Frame {
    centre: Vec3,
    normal: Vec3,
    right: Vec3,
    up: Vec3,
}

/// The least of `up` that has to lie across the surface, as a share of its
/// length, for the stamp's top to be pointed by it. Under that the top
/// points any way across the surface, as it does with no `up` at all.
///
/// `up` less its part along the normal is worked out to about six
/// roundings of `up`'s length (three in the subtraction, and the normal
/// being a unit to a rounding or two), each 1.2 parts in ten million. Kept
/// when it is over a thousandth, it is across the surface to 7 parts in ten
/// thousand; under that it is mostly rounding, and made a unit it pointed
/// anywhere, the normal's own way among them, which left the stamp's three
/// axes far from square (`right` 0.05 long, found by the review of pull
/// request 289). What passes over bricks takes the axes for square
/// ([`swept`]): 7 parts in ten thousand over the 554 voxels of the longest
/// diagonal of the largest box is 0.4 of a voxel, inside the voxel it
/// allows.
const LEAST_ACROSS: f32 = 1.0e-3;

/// How far from square and from unit length a stamp's axes may be.
const SQUARE_TO: f32 = 2.0e-3;

impl Frame {
    /// Whether the three axes are of unit length and square to each other,
    /// to [`SQUARE_TO`].
    fn is_square(&self) -> bool {
        let unit = |axis: Vec3| (axis.length() - 1.0).abs() < SQUARE_TO;
        let square = |one: Vec3, other: Vec3| one.dot(other).abs() < SQUARE_TO;
        unit(self.normal)
            && unit(self.right)
            && unit(self.up)
            && square(self.normal, self.right)
            && square(self.normal, self.up)
            && square(self.right, self.up)
    }

    #[debug_ensures(
        ret.as_ref().is_none_or(Frame::is_square),
        "a stamp's axes are of unit length and square to each other"
    )]
    fn of(placement: &Placement) -> Option<Self> {
        let finite = placement.centre.is_finite()
            && placement.normal.is_finite()
            && placement.up.is_finite()
            && placement.radius.is_finite()
            && placement.height.is_finite();
        if !finite || placement.radius <= 0.0 {
            return None;
        }
        let normal = placement.normal.try_normalize()?;
        // The top of the image, laid into the surface.
        let lying = placement.up - normal * placement.up.dot(normal);
        // Where enough of it lies across the surface to say which way: see
        // `LEAST_ACROSS`. Asked this way round so that a length that is not
        // a number points nowhere.
        let pointed = lying.length() > placement.up.length() * LEAST_ACROSS;
        let up = pointed
            .then(|| lying.try_normalize())
            .flatten()
            .unwrap_or_else(|| normal.any_orthonormal_vector());
        // Seen from outside with `up` up the screen, this is to the right.
        let right = up.cross(normal);
        Some(Self { centre: placement.centre, normal, right, up })
    }

    /// The mirror image. Each axis is reflected, and `right` is NOT worked
    /// out again from the other two: a mirror turns a right hand into a
    /// left, and the cross product would quietly turn it back, pressing the
    /// image the wrong way round on the far side.
    fn flipped(self, flip: Flip) -> Self {
        Self {
            centre: flip.point(self.centre),
            normal: flip.direction(self.normal),
            right: flip.direction(self.right),
            up: flip.direction(self.up),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brick::{Brick, INSIDE, OUTSIDE};
    use crate::brush::BrushScratch;
    use crate::brush::MirrorAxis;
    use crate::brush::alpha::BuiltIn;
    use crate::mask::PROTECTED;
    use crate::testing::{
        Kept, assert_marked_no_more_than, assert_marked_where_drawn_differently, assert_same_field,
        float_in, meshes, painted_cells, stored_mask,
        tally::{Grid, counted},
    };
    use proptest::prelude::*;
    use proptest::test_runner::TestCaseResult;
    use std::collections::BTreeSet;

    const VOXEL: f32 = 0.5;
    const HALF: f32 = 12.0;

    /// A block 24 mm on a side about the origin. Stamps go on its top, +z.
    fn block() -> Volume {
        let mut volume = Volume::new(VOXEL);
        let reach = Vec3::splat(HALF + NARROW_BAND * VOXEL * 2.0);
        volume.edit_box(-reach, reach, move |position, _| {
            let outside = position.abs() - Vec3::splat(HALF);
            let distance = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
            (distance / VOXEL).clamp(INSIDE, OUTSIDE)
        });
        volume.take_dirty(&mut Vec::new());
        volume
    }

    fn on_top(x: f32, y: f32, radius: f32, height: f32) -> Placement {
        Placement { centre: Vec3::new(x, y, HALF), normal: Vec3::Z, up: Vec3::Y, radius, height }
    }

    /// One gesture of one stamp, start to finish.
    fn pressed(alpha: &Alpha, placement: Placement, symmetry: Symmetry) -> Volume {
        let mut volume = block();
        let mut gesture = StampGesture::new();
        gesture.begin();
        gesture
            .apply(BrushScratch::new().settle(&mut volume), alpha, &placement, symmetry, Vec3::ZERO)
            .expect("a stamp");
        gesture.end();
        volume
    }

    /// How high the top surface is above the block's own top at `(x, y)`,
    /// in millimetres: where the field changes sign up the column.
    fn rise(volume: &Volume, x: f32, y: f32) -> f32 {
        let mut below = -6.0_f32;
        let mut step = 0.05_f32;
        // Walk up from well inside until the field is no longer negative.
        while below < 8.0 && volume.sample_world(Vec3::new(x, y, HALF + below + step)) < 0.0 {
            below += step;
        }
        // Then close in.
        for _ in 0..12 {
            step *= 0.5;
            if volume.sample_world(Vec3::new(x, y, HALF + below + step)) < 0.0 {
                below += step;
            }
        }
        below
    }

    /// An image with one bright blob up and to the right of its middle, and
    /// nothing anywhere else: which way round it lands is unmistakable.
    fn off_centre() -> Alpha {
        let size = 32;
        let mut heights = vec![0.0; size * size];
        for row in 0..size {
            for column in 0..size {
                let x = (column as f32 + 0.5) / size as f32 * 2.0 - 1.0;
                let y = 1.0 - (row as f32 + 0.5) / size as f32 * 2.0;
                let from_blob = ((x - 0.45).powi(2) + (y - 0.45).powi(2)).sqrt();
                heights[row * size + column] = (1.0 - from_blob / 0.3).clamp(0.0, 1.0);
            }
        }
        Alpha::from_heights(size, size, &heights).expect("a square of heights")
    }

    /// A stamp raises the surface by its image: the full height where the
    /// image is white, nothing where it is black, and not a bit of the field
    /// outside its square.
    #[test]
    fn a_stamp_raises_the_surface_by_its_image_and_touches_nothing_else() {
        let rivet = Alpha::built_in(BuiltIn::Rivet);
        let before = block();
        let after = pressed(&rivet, on_top(1.0, -0.5, 4.0, 1.5), Symmetry::OFF);

        // The middle of a rivet is its flat top.
        assert!((rise(&after, 1.0, -0.5) - 1.5).abs() < 0.05, "{}", rise(&after, 1.0, -0.5));
        assert!((rise(&after, 2.0, 0.5) - 1.5).abs() < 0.05, "the top of a rivet is not flat");
        // Past its bevel, still inside the square, the surface has not moved.
        assert!(rise(&after, 1.0 + 3.8, -0.5).abs() < 0.02, "{}", rise(&after, 4.8, -0.5));
        // Half way up the bevel it is part way up. 0.6 to 0.85 of 4 mm is
        // 2.4 to 3.4 mm out, so 2.9 is the middle of the ramp.
        let on_the_bevel = rise(&after, 1.0 + 2.9, -0.5);
        assert!(on_the_bevel > 0.4 && on_the_bevel < 1.1, "the bevel is at {on_the_bevel}");

        // Outside the square nothing is so much as rounded differently.
        let (mut same, mut moved) = (0, 0);
        for z in -40..=40 {
            for y in -40..=40 {
                for x in -40..=40 {
                    let voxel = IVec3::new(x, y, z);
                    let (was, now) = (before.sample_voxel(voxel), after.sample_voxel(voxel));
                    assert!(now.is_finite() && (INSIDE..=OUTSIDE).contains(&now), "{voxel}: {now}");
                    let across = voxel.as_vec3() * VOXEL - Vec3::new(1.0, -0.5, 0.0);
                    if across.x.abs().max(across.y.abs()) >= 4.0 {
                        assert_eq!(was.to_bits(), now.to_bits(), "{voxel} is outside the stamp");
                        same += 1;
                    } else {
                        moved += usize::from(was != now);
                    }
                }
            }
        }
        assert!(same > 100_000 && moved > 500, "{same} compared, {moved} moved");
    }

    /// A negative height engraves, by as much.
    #[test]
    fn a_negative_height_engraves() {
        let rivet = Alpha::built_in(BuiltIn::Rivet);
        let after = pressed(&rivet, on_top(0.0, 0.0, 4.0, -1.5), Symmetry::OFF);
        assert!((rise(&after, 0.0, 0.0) + 1.5).abs() < 0.05, "{}", rise(&after, 0.0, 0.0));
        assert!(rise(&after, 3.8, 0.0).abs() < 0.02);
    }

    /// Every event of a drag is worked out from the surface as it was when
    /// the gesture began. So a stamp dragged out and back in is the stamp at
    /// the size it ended at and nothing of the sizes it passed through, and
    /// a stamp grown past its first copy is the same as one made that size
    /// at once.
    #[test]
    fn a_drag_replaces_the_stamp_and_never_presses_it_in_twice() {
        let bolt = Alpha::built_in(BuiltIn::Bolt);
        let dragged = |sizes: &[(f32, f32)]| {
            let mut volume = block();
            let mut gesture = StampGesture::new();
            gesture.begin();
            for (radius, height) in sizes {
                gesture
                    .apply(
                        BrushScratch::new().settle(&mut volume),
                        &bolt,
                        &on_top(0.5, 0.5, *radius, *height),
                        Symmetry::OFF,
                        Vec3::ZERO,
                    )
                    .expect("a stamp");
            }
            assert!(gesture.is_active());
            gesture.end();
            assert!(!gesture.is_active());
            volume
        };
        let small = dragged(&[(2.0, 1.0)]);
        assert_same_field(
            &dragged(&[(1.0, 0.5), (5.0, 2.0), (3.0, 1.0), (2.0, 1.0)]),
            &small,
            "a stamp dragged out and back is not the stamp it ended as",
        );
        // Grown well past what was first copied, in one step and in many.
        let large = dragged(&[(7.0, 2.5)]);
        assert_same_field(&dragged(&[(1.0, 0.3), (7.0, 2.5)]), &large, "grown in one step");
        let steps: Vec<(f32, f32)> =
            (1..=28).map(|step| (step as f32 * 0.25, step as f32 * 2.5 / 28.0)).collect();
        assert_same_field(&dragged(&steps), &large, "grown a quarter millimetre at a time");
        // And the control: those two sizes are different stamps.
        assert!((rise(&small, 0.5, 0.5) - rise(&large, 0.5, 0.5)).abs() > 1.0);
    }

    /// Cancelling puts the field back to the bit, and so does a stamp that
    /// is refused.
    #[test]
    fn a_cancelled_or_refused_stamp_leaves_the_field_as_it_was() {
        let dome = Alpha::built_in(BuiltIn::Dome);
        let untouched = block();

        let mut volume = block();
        let mut gesture = StampGesture::new();
        gesture.begin();
        gesture
            .apply(
                BrushScratch::new().settle(&mut volume),
                &dome,
                &on_top(0.0, 0.0, 3.0, 2.0),
                Symmetry::OFF,
                Vec3::ZERO,
            )
            .unwrap();
        assert!(rise(&volume, 0.0, 0.0) > 1.5, "the stamp was not pressed in the first place");
        gesture.cancel(BrushScratch::new().settle(&mut volume));
        assert!(!gesture.is_active());
        assert_same_field(&volume, &untouched, "a cancelled stamp left a mark");

        // Refused part way through a drag: the stamp already there goes.
        gesture.begin();
        gesture
            .apply(
                BrushScratch::new().settle(&mut volume),
                &dome,
                &on_top(0.0, 0.0, 3.0, 2.0),
                Symmetry::OFF,
                Vec3::ZERO,
            )
            .unwrap();
        let huge = on_top(0.0, 0.0, MAX_STAMP_SIDE as f32 * VOXEL, 1.0);
        assert_eq!(
            gesture.apply(
                BrushScratch::new().settle(&mut volume),
                &dome,
                &huge,
                Symmetry::OFF,
                Vec3::ZERO
            ),
            Err(StampError::TooBig)
        );
        assert_same_field(&volume, &untouched, "a stamp too big to lock left the last one behind");
        assert!(gesture.is_active(), "a refusal ended the gesture, so the drag cannot come back");
        // And it can come back.
        gesture
            .apply(
                BrushScratch::new().settle(&mut volume),
                &dome,
                &on_top(0.0, 0.0, 3.0, 2.0),
                Symmetry::OFF,
                Vec3::ZERO,
            )
            .unwrap();
        assert!(rise(&volume, 0.0, 0.0) > 1.5, "the drag came back and nothing was pressed");
        gesture.cancel(BrushScratch::new().settle(&mut volume));

        for broken in [
            Placement { radius: 0.0, ..on_top(0.0, 0.0, 3.0, 2.0) },
            Placement { radius: -2.0, ..on_top(0.0, 0.0, 3.0, 2.0) },
            Placement { radius: f32::NAN, ..on_top(0.0, 0.0, 3.0, 2.0) },
            Placement { height: f32::INFINITY, ..on_top(0.0, 0.0, 3.0, 2.0) },
            Placement { normal: Vec3::ZERO, ..on_top(0.0, 0.0, 3.0, 2.0) },
            Placement { centre: Vec3::splat(f32::NAN), ..on_top(0.0, 0.0, 3.0, 2.0) },
        ] {
            gesture.begin();
            assert_eq!(
                gesture.apply(
                    BrushScratch::new().settle(&mut volume),
                    &dome,
                    &broken,
                    Symmetry::OFF,
                    Vec3::ZERO
                ),
                Err(StampError::Degenerate),
                "{broken:?}"
            );
            gesture.end();
            assert_same_field(&volume, &untouched, "a stamp with no shape left a mark");
        }
    }

    /// The top of the image points where it is told to, and the image is
    /// not mirrored: its right is on the right, seen from outside.
    #[test]
    fn the_image_lands_the_way_up_it_is_turned_and_the_right_way_round() {
        let blob = off_centre();
        // The blob is at (0.45, 0.45) of the square, so with a 4 mm stamp it
        // is 1.8 mm right and 1.8 mm up from the middle.
        let raised = |volume: &Volume, x: f32, y: f32| rise(volume, x, y) > 0.8;
        let placed = |up: Vec3| {
            pressed(&blob, Placement { up, ..on_top(0.0, 0.0, 4.0, 1.5) }, Symmetry::OFF)
        };

        let upright = placed(Vec3::Y);
        assert!(raised(&upright, 1.8, 1.8), "the blob is not up and to the right");
        for (x, y) in [(-1.8, 1.8), (1.8, -1.8), (-1.8, -1.8)] {
            assert!(!raised(&upright, x, y), "the blob is also at {x} {y}");
        }
        // Top pointing along +x: a quarter turn clockwise seen from above,
        // which takes up-right to down-right.
        let turned = placed(Vec3::X);
        assert!(raised(&turned, 1.8, -1.8), "a quarter turn did not carry the blob round");
        assert!(!raised(&turned, 1.8, 1.8));
        // Upside down.
        let inverted = placed(-Vec3::Y);
        assert!(raised(&inverted, -1.8, -1.8));
        // Only the part of `up` along the surface counts, and with none the
        // stamp is still pressed, somewhere, the same way each time.
        assert_same_field(&placed(Vec3::new(0.0, 3.0, 9.0)), &upright, "the lift in `up` counted");
        assert_same_field(&placed(Vec3::Z), &placed(Vec3::ZERO), "no direction is not one answer");
    }

    /// A mirrored stamp is the mirror image, and where the two overlap they
    /// agree.
    #[test]
    fn a_mirrored_stamp_is_the_mirror_image_even_where_the_two_overlap() {
        let blob = off_centre();
        let symmetric = |volume: &Volume, what: &str| {
            let mut compared = 0;
            for z in 10..=40 {
                for y in -30..=30 {
                    for x in 1..=40 {
                        let (here, there) = (
                            volume.sample_voxel(IVec3::new(x, y, z)),
                            volume.sample_voxel(IVec3::new(-x, y, z)),
                        );
                        assert!(
                            (here - there).abs() < 1.0e-4,
                            "{what}: {x} {y} {z}: {here} {there}"
                        );
                        compared += 1;
                    }
                }
            }
            assert!(compared > 50_000);
        };

        // Well clear of the plane: the blob is on the outer side of each.
        let apart = pressed(&blob, on_top(6.0, 0.0, 4.0, 1.5), Symmetry::X);
        symmetric(&apart, "apart");
        assert!(rise(&apart, 6.0 + 1.8, 1.8) > 0.8, "the stamp itself is not there");
        assert!(rise(&apart, -6.0 - 1.8, 1.8) > 0.8, "the twin's blob is not the mirror image");
        assert!(rise(&apart, -6.0 + 1.8, 1.8) < 0.2, "the twin was pressed the same way round");
        // The control: without the mirror there is nothing on the far side.
        let alone = pressed(&blob, on_top(6.0, 0.0, 4.0, 1.5), Symmetry::OFF);
        assert!(rise(&alone, -6.0 - 1.8, 1.8).abs() < 0.02);

        // Close enough that the two squares overlap across the plane.
        let dome = Alpha::built_in(BuiltIn::Dome);
        let close = pressed(&dome, on_top(1.5, 0.0, 4.0, 2.0), Symmetry::X);
        symmetric(&close, "overlapping");
        // On the plane itself both domes are part way down their sides, and
        // the surface is at the higher of the two, not their sum and not
        // whichever was written last.
        let one = pressed(&dome, on_top(1.5, 0.0, 4.0, 2.0), Symmetry::OFF);
        assert!((rise(&close, 0.0, 0.0) - rise(&one, 0.0, 0.0)).abs() < 0.05);
        assert!(rise(&close, 0.0, 0.0) > 1.0);
    }

    /// The block cut down to a wall across X, `half` millimetres each side of
    /// the plane; or with `half` negative, the block with a slot that wide
    /// through it.
    fn across(half: f32) -> Volume {
        let mut volume = Volume::new(VOXEL);
        let reach = Vec3::splat(HALF + NARROW_BAND * VOXEL * 2.0);
        volume.edit_box(-reach, reach, move |position, _| {
            let outside = position.abs() - Vec3::splat(HALF);
            let block = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
            let wall = position.x.abs() - half.abs();
            (block.max(wall * half.signum()) / VOXEL).clamp(INSIDE, OUTSIDE)
        });
        volume.take_dirty(&mut Vec::new());
        volume
    }

    /// Where the surface is along the line at `y`, `z`, going from `from`
    /// millimetres along X by `step`: the first place the field changes sign.
    fn crossing(volume: &Volume, from: f32, step: f32, y: f32, z: f32) -> Option<f32> {
        let at = |x: f32| volume.sample_world(Vec3::new(x, y, z));
        (0..900).map(|i| from + step * i as f32).find(|x| (at(*x) < 0.0) != (at(x + step) < 0.0))
    }

    /// Issue 291: on a face that looks along the mirror's axis both sides
    /// take the picture, each by its height, however near the two are to one
    /// another: a block, a wall, a wall thinner than the stamp is tall and a
    /// slot whose sides look at each other. A wall stays one wall, solid
    /// between the two. And pressed a little askew, where the two pictures
    /// are not quite equally high over a voxel and there is no tie.
    #[test]
    fn a_mirrored_stamp_on_faces_that_look_along_the_axis_presses_both() {
        let alpha = Alpha::built_in(BuiltIn::Rivet);
        let mut wrong = Vec::new();
        for half in [12.0_f32, 3.0, 1.5, 1.0, -3.0] {
            for (askew, height) in [(0.0_f32, 1.5_f32), (0.05, 1.5), (0.0, 2.5), (0.05, -0.5)] {
                let outward = half.signum();
                let placement = Placement {
                    centre: Vec3::new(half.abs(), 0.0, 0.7),
                    normal: Vec3::new(outward, askew, 0.0).normalize(),
                    up: Vec3::Y,
                    radius: 4.0,
                    height,
                };
                let case = format!("half {half}, askew {askew}, height {height}");
                let mut volume = across(half);
                let mut gesture = StampGesture::new();
                gesture.begin();
                gesture
                    .apply(
                        BrushScratch::new().settle(&mut volume),
                        &alpha,
                        &placement,
                        Symmetry::X,
                        Vec3::ZERO,
                    )
                    .expect("a stamp");
                gesture.end();
                // From the air toward each face, at the middle of the rivet.
                let (from, step) = if half > 0.0 { (18.0, -0.02) } else { (0.0, 0.02) };
                for side in [1.0_f32, -1.0] {
                    let x = crossing(&volume, side * from, side * step, 0.0, 0.7);
                    let rose = x.map(|x| (x.abs() - half.abs()) * outward);
                    if !rose.is_some_and(|rose| (rose - height).abs() < 0.2) {
                        wrong.push(format!("{case}, side {side}: rose {rose:?}"));
                    }
                }
                if half > 0.0 && height > 0.0 {
                    let mut x = 0.1 - half;
                    while x < half - 0.05 {
                        let inside = volume.sample_world(Vec3::new(x, 0.0, 0.7));
                        if inside >= 0.0 {
                            wrong.push(format!("{case}: a hollow at {x}"));
                            break;
                        }
                        x += 0.1;
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// Every face of a bar with three or four of them, and both sides of a
    /// ridge and of a groove 64 degrees wide, take the picture alike, raised
    /// and engraved, and what is raised is not torn (issue 291). Three copies
    /// round an axis are 120 degrees apart and four are 90, so which twins are
    /// back to back, and which of two equal shifts wins, both tell here.
    #[test]
    fn copies_round_an_axis_and_across_a_bend_press_every_face_alike() {
        let alpha = Alpha::built_in(BuiltIn::Rivet);
        let block = |p: Vec3| (p.abs() - Vec3::splat(11.0)).max_element();
        let mut wrong = Vec::new();
        let mut press = |name: String,
                         field: &(dyn Fn(Vec3) -> f32 + Sync),
                         (centre, normal): (Vec3, Vec3),
                         height: f32,
                         symmetry: Symmetry,
                         faces: &[(Vec3, Vec3)]| {
            let mut volume = Volume::new(0.5);
            let field = |p: Vec3| field(p).max(block(p));
            volume.edit_box(Vec3::splat(-14.0), Vec3::splat(14.0), |p, _| {
                (field(p) / 0.5).clamp(INSIDE, OUTSIDE)
            });
            let up = if normal.z == 0.0 { Vec3::Z } else { Vec3::Y };
            let mut gesture = StampGesture::new();
            gesture.begin();
            let placement = Placement { centre, normal, up, radius: 4.0, height };
            let mut scratch = BrushScratch::new();
            let settled = scratch.settle(&mut volume);
            gesture.apply(settled, &alpha, &placement, symmetry, Vec3::ZERO).expect("a stamp");
            gesture.end();
            for (centre, normal) in faces {
                // Outward from the face to the first of the air.
                let mut rose = -1.5_f32;
                while rose < 6.0 && volume.sample_world(*centre + *normal * rose) < 0.0 {
                    rose += 0.02;
                }
                if (rose - height).abs() > 0.1 {
                    wrong.push(format!("{name}, height {height}, facing {normal}: rose {rose}"));
                }
            }
            let mut torn = 0;
            for z in -22..=22 {
                for y in -22..=22 {
                    for x in -22..=22 {
                        let p = IVec3::new(x, y, z).as_vec3() * 0.5;
                        let now = volume.sample_world(p);
                        torn += usize::from(height > 0.0 && field(p) < -0.25 && now >= 0.0);
                    }
                }
            }
            torn
        };
        for height in [1.5_f32, 2.5, -0.5] {
            for copies in [3_u8, 4] {
                for inside in [1.5_f32, 2.5] {
                    let turn = |i: u8| {
                        glam::Quat::from_rotation_z(
                            std::f32::consts::TAU * f32::from(i) / f32::from(copies),
                        )
                    };
                    let outward: Vec<Vec3> = (0..copies).map(|i| turn(i) * Vec3::X).collect();
                    let faces: Vec<(Vec3, Vec3)> =
                        (outward.iter()).map(|out| (*out * inside + Vec3::Z * 0.3, *out)).collect();
                    let bar = |p: Vec3| {
                        outward.iter().map(|out| p.dot(*out) - inside).fold(f32::MIN, f32::max)
                    };
                    let symmetry = Symmetry::OFF.with_radial(copies, MirrorAxis::Z);
                    let torn = press(
                        format!("{copies} faces {inside} from the axis"),
                        &bar,
                        faces[0],
                        height,
                        symmetry,
                        &faces,
                    );
                    assert_eq!(torn, 0, "{copies} faces {inside} from the axis, height {height}");
                }
            }
            let (along, across) = 32.0_f32.to_radians().sin_cos();
            for (name, way) in [("a ridge", 1.0_f32), ("a groove", -1.0)] {
                let half = 2.0;
                let sides = |p: Vec3| way * (p.x.abs() * across + way * p.z * along - half);
                let normal = Vec3::new(way * across, 0.0, along);
                let z = -way;
                let centre = Vec3::new((half - way * z * along) / across, 0.3, z);
                let flip = Vec3::new(-1.0, 1.0, 1.0);
                let both = [(centre, normal), (centre * flip, normal * flip)];
                let two = press(name.to_string(), &sides, both[0], height, Symmetry::X, &both);
                // One stamp by itself reads through a gap into the wall across
                // it. Its mirror does the same there, and no more.
                let one =
                    press(name.to_string(), &sides, both[0], height, Symmetry::OFF, &both[..1]);
                assert!(two <= 2 * one, "{name}, height {height}: {two} torn out, {one} by one");
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// A plate six millimetres thick, top at z = 3 and underside at z = -3.
    fn plate() -> Volume {
        let mut volume = Volume::new(VOXEL);
        let size = Vec3::new(HALF, HALF, 3.0);
        let reach = size + Vec3::splat(NARROW_BAND * VOXEL * 2.0);
        volume.edit_box(-reach, reach, move |position, _| {
            let outside = position.abs() - size;
            let distance = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
            (distance / VOXEL).clamp(INSIDE, OUTSIDE)
        });
        volume.take_dirty(&mut Vec::new());
        volume
    }

    fn on_the_plate(radius: f32, height: f32) -> Placement {
        Placement { centre: Vec3::new(0.0, 0.0, 3.0), normal: Vec3::Z, up: Vec3::Y, radius, height }
    }

    /// A rivet on a plate raises the top and leaves the underside alone, to
    /// the bit: the shift fades out with depth. Raised or engraved, the
    /// surface itself still moves by the whole height.
    #[test]
    fn a_stamp_moves_the_near_side_and_not_the_far_side_of_a_plate() {
        let rivet = Alpha::built_in(BuiltIn::Rivet);
        let untouched = plate();
        for height in [0.5, -0.5] {
            let mut volume = plate();
            let mut gesture = StampGesture::new();
            gesture.begin();
            gesture
                .apply(
                    BrushScratch::new().settle(&mut volume),
                    &rivet,
                    &on_the_plate(4.0, height),
                    Symmetry::OFF,
                    Vec3::ZERO,
                )
                .unwrap();
            gesture.end();
            // The top moved by the whole height, in the middle of the rivet.
            let top = (0..200)
                .map(|step| 6.0 - step as f32 * 0.02)
                .find(|z| volume.sample_world(Vec3::new(0.0, 0.0, *z)) < 0.0)
                .expect("the plate has a top");
            assert!((top - (3.0 + height)).abs() < 0.05, "at {height}: the top is at {top}");
            // A band, the depth of an engraving, twice the height and a
            // voxel: 2 + 0.5 + 1 + 0.5 mm at most. Below z = -1 nothing.
            let mut compared = 0;
            for z in -14..=-2 {
                for y in -12..=12 {
                    for x in -12..=12 {
                        let voxel = IVec3::new(x, y, z);
                        assert_eq!(
                            volume.sample_voxel(voxel).to_bits(),
                            untouched.sample_voxel(voxel).to_bits(),
                            "at {height}: {voxel} is on the far side and moved"
                        );
                        compared += 1;
                    }
                }
            }
            assert!(compared > 5000);
        }
    }

    #[test]
    fn the_shift_is_whole_at_the_surface_and_gone_at_depth_and_never_folds() {
        let (band, voxel) = (2.0, 0.5);
        for height in [0.3_f32, 2.0, -0.3, -2.0] {
            // Whole from far above down to a band under the lower of the
            // old surface and the new one.
            let floor = height.min(0.0);
            for along in [9.0, height.max(0.0), 0.0, floor, floor - band] {
                assert_eq!(near(along, height, band, voxel), 1.0, "{height} at {along}");
            }
            let gone = floor - band - 2.0 * height.abs() - voxel;
            // The end of the fade is where a subtraction rounds: nothing to
            // within that, and exactly nothing a little past it.
            assert!(near(gone, height, band, voxel) < 1.0e-6, "{height} at {gone}");
            assert_eq!(near(gone - 5.0, height, band, voxel), 0.0);
            // Where a voxel reads from goes up as the voxel does: two
            // voxels never read past each other, which would fold the
            // field over.
            let reads_from = |along: f32| along - height * near(along, height, band, voxel);
            let mut last = reads_from(-12.0);
            for step in 1..=480 {
                let now = reads_from(-12.0 + step as f32 * 0.05);
                assert!(now > last, "{height}: the read went backwards at step {step}");
                last = now;
            }
        }
    }

    /// A copy taken for a low stamp is not used for a tall one, even when
    /// the tall one fits inside the same box: its reads land further away.
    /// Low and wide and then tall and narrow is the tall stamp, to the bit.
    #[test]
    fn a_taller_stamp_in_the_same_box_gets_a_copy_that_reaches_far_enough() {
        let dome = Alpha::built_in(BuiltIn::Dome);
        let dragged = |stamps: &[(f32, f32)], symmetry: Symmetry| {
            let mut volume = plate();
            let mut gesture = StampGesture::new();
            gesture.begin();
            for (radius, height) in stamps {
                gesture
                    .apply(
                        BrushScratch::new().settle(&mut volume),
                        &dome,
                        &on_the_plate(*radius, *height),
                        symmetry,
                        Vec3::X,
                    )
                    .unwrap();
            }
            gesture.end();
            volume
        };
        // The second is taller than the plate is thick, so its reads come
        // from the air on the far side by way of everything between.
        for (tall, symmetry) in [(4.0, Symmetry::OFF), (-4.0, Symmetry::OFF), (-4.0, Symmetry::X)] {
            let tall = (2.0, tall);
            assert_same_field(
                &dragged(&[(8.0, 0.1), tall], symmetry),
                &dragged(&[tall], symmetry),
                "a tall stamp after a low wide one is not the tall stamp",
            );
        }
    }

    /// The one place the copy's padding is all that stands between a stamp
    /// and a wrong answer: engraving under an overhang. An engraving reads
    /// from further OUT, past the top of its box, and under a ceiling what
    /// is out there is not air. A copy padded for a shallow stamp, reused
    /// for a deep one that fits the same box, read the ceiling as the rim
    /// of its own snapshot: measured, as a different field.
    #[test]
    fn a_deeper_engraving_under_an_overhang_reads_what_is_really_above_it() {
        let dome = Alpha::built_in(BuiltIn::Dome);
        // The plate, and a second slab over it with a gap of 19 mm between:
        // its underside is just past the top of the box a shallow stamp of
        // radius 8 locks.
        let under_a_ceiling = || {
            let mut volume = Volume::new(VOXEL);
            let size = Vec3::new(HALF, HALF, 3.0);
            let ceiling = Vec3::new(0.0, 0.0, 25.0);
            let reach = Vec3::new(HALF, HALF, 30.0) + Vec3::splat(NARROW_BAND * VOXEL * 2.0);
            volume.edit_box(-reach, reach, move |position, _| {
                let slab = |centre: Vec3| {
                    let outside = (position - centre).abs() - size;
                    outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0)
                };
                (slab(Vec3::ZERO).min(slab(ceiling)) / VOXEL).clamp(INSIDE, OUTSIDE)
            });
            volume.take_dirty(&mut Vec::new());
            volume
        };
        let dragged = |stamps: &[(f32, f32)], symmetry: Symmetry| {
            let mut volume = under_a_ceiling();
            let mut gesture = StampGesture::new();
            gesture.begin();
            for (radius, height) in stamps {
                gesture
                    .apply(
                        BrushScratch::new().settle(&mut volume),
                        &dome,
                        &on_the_plate(*radius, *height),
                        symmetry,
                        Vec3::X,
                    )
                    .unwrap();
            }
            gesture.end();
            volume
        };
        let deep = (2.0, -4.0);
        // With a mirror the copies are of whole boxes, and it is the height
        // they were taken for that says they are too small.
        for symmetry in [Symmetry::OFF, Symmetry::X] {
            assert_same_field(
                &dragged(&[(8.0, -0.1), deep], symmetry),
                &dragged(&[deep], symmetry),
                "a deep engraving after a shallow wide one is not the deep engraving",
            );
        }
    }

    /// The mask holds a stamp off, as it does every other edit.
    #[test]
    fn a_stamp_respects_the_mask() {
        let dome = Alpha::built_in(BuiltIn::Dome);
        let masked = || {
            let mut volume = block();
            volume.edit_mask(IVec3::splat(-60), IVec3::splat(60), |_, at, _| {
                if at.x < 0.0 { PROTECTED } else { 0 }
            });
            volume
        };
        let untouched = masked();
        let mut volume = masked();
        let mut gesture = StampGesture::new();
        gesture.begin();
        gesture
            .apply(
                BrushScratch::new().settle(&mut volume),
                &dome,
                &on_top(0.0, 0.0, 4.0, 2.0),
                Symmetry::OFF,
                Vec3::ZERO,
            )
            .unwrap();
        gesture.end();
        assert!(rise(&volume, 1.0, 0.0) > 1.2, "the free half was not stamped");
        for z in 14..=40 {
            for y in -12..=12 {
                for x in -12..0 {
                    let voxel = IVec3::new(x, y, z);
                    assert_eq!(
                        volume.sample_voxel(voxel).to_bits(),
                        untouched.sample_voxel(voxel).to_bits(),
                        "{voxel} is protected and moved"
                    );
                }
            }
        }
    }

    /// A stamp as high as it is wide, a little under the largest a stamp
    /// may be, is pressed. It took the gesture down: its box was under the
    /// limit on a box and its copy, padded by the stamp's height and a
    /// quarter more each side, was over what a copy holds. See
    /// [`Locks::of`].
    #[test]
    fn a_tall_stamp_under_the_limit_is_pressed() {
        let dome = Alpha::built_in(BuiltIn::Dome);
        // 34.6 voxels from its middle to its edge, and as high.
        let radius = 34.6 * VOXEL;
        assert!(radius < largest_radius(VOXEL, 1.0), "the fixture is past the largest");
        let mut volume = block();
        let mut gesture = StampGesture::new();
        gesture.begin();
        let pressed = gesture.apply(
            BrushScratch::new().settle(&mut volume),
            &dome,
            &on_top(0.0, 0.0, radius, radius),
            Symmetry::OFF,
            Vec3::ZERO,
        );
        gesture.end();
        assert_eq!(pressed, Ok(()));
        assert!(rise(&volume, 0.0, 0.0) > 5.0, "nothing was pressed");
    }

    /// The stamp as it is dragged out in the application, at each height
    /// it can be set to and each way up: at the largest radius it is
    /// pressed, the copy it needs is one a copy may be, and a twentieth
    /// larger and two voxels it is refused, so the largest is the largest
    /// to within that.
    #[test]
    fn the_largest_stamp_is_pressed_and_one_a_little_larger_is_not() {
        let dome = Alpha::built_in(BuiltIn::Dome);
        for share in [0.02, 0.35, -1.0, 1.0] {
            let largest = largest_radius(VOXEL, share);
            let mut volume = block();
            let mut gesture = StampGesture::new();
            gesture.begin();
            let at = |radius: f32| on_top(0.3, -0.2, radius, radius * share);
            assert_eq!(
                gesture.apply(
                    BrushScratch::new().settle(&mut volume),
                    &dome,
                    &at(largest),
                    Symmetry::OFF,
                    Vec3::ZERO
                ),
                Ok(()),
                "a share of {share}: the largest, {largest} mm, was refused"
            );
            assert_eq!(
                gesture.apply(
                    BrushScratch::new().settle(&mut volume),
                    &dome,
                    &at(largest * 1.05 + 2.0 * VOXEL),
                    Symmetry::OFF,
                    Vec3::ZERO
                ),
                Err(StampError::TooBig),
                "a share of {share}: more than the largest was pressed"
            );
            gesture.end();
        }
    }

    /// A ball about the origin, `radius` millimetres at a voxel of
    /// `voxel`: a surface that faces every way, with whole bricks of one
    /// value inside it and round it.
    fn ball(voxel: f32, radius: f32) -> Volume {
        let mut volume = Volume::new(voxel);
        volume.seed_sphere(Vec3::ZERO, radius);
        volume.take_dirty(&mut Vec::new());
        volume
    }

    /// Two walls facing each other across the plane `x = 0`, their near
    /// faces at `x = 4` and `x = -4`: a stamp on one, mirrored, passes
    /// over the other's.
    fn two_walls() -> Volume {
        let mut volume = Volume::new(VOXEL);
        let reach = Vec3::splat(HALF + NARROW_BAND * VOXEL * 2.0);
        volume.edit_box(-reach, reach, move |position, _| {
            let wall = |middle: f32| {
                let outside = (position - Vec3::new(middle, 0.0, 0.0)).abs()
                    - Vec3::new(4.0, HALF - 2.0, HALF - 2.0);
                outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0)
            };
            (wall(8.0).min(wall(-8.0)) / VOXEL).clamp(INSIDE, OUTSIDE)
        });
        volume.take_dirty(&mut Vec::new());
        volume
    }

    /// A plate at a voxel of `voxel`, 28 mm square about the origin's
    /// axis, its top at `top` and `thick` millimetres through: a body with
    /// a far face, which a ball has not.
    fn plate_of(voxel: f32, top: f32, thick: f32) -> Volume {
        let mut volume = Volume::new(voxel);
        let half = Vec3::new(14.0, 14.0, thick * 0.5);
        let middle = Vec3::new(0.0, 0.0, top - thick * 0.5);
        let reach = half + Vec3::splat(NARROW_BAND * voxel * 2.0);
        volume.edit_box(middle - reach, middle + reach, move |position, _| {
            let outside = (position - middle).abs() - half;
            let distance = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
            (distance / voxel).clamp(INSIDE, OUTSIDE)
        });
        volume.take_dirty(&mut Vec::new());
        volume
    }

    /// Every brick of `volume` that holds one value at the end of the band
    /// stored as the tile it is, as a body that was voxelised or seeded
    /// has its inside and a body built a voxel at a time has not.
    fn tiled(mut volume: Volume) -> Volume {
        let coords: Vec<BrickCoord> = volume.brick_coords().collect();
        for coord in coords {
            if let Some(value) = volume.brick(coord).and_then(Brick::is_collapsible) {
                volume.insert_brick(coord, Brick::Uniform(value));
            }
        }
        volume.take_dirty(&mut Vec::new());
        volume
    }

    /// Two thick walls at a voxel of a quarter millimetre, facing each
    /// other across the plane `x = 0` from further apart than a stamp's
    /// box is wide: near faces at 12 mm and far faces at 40, 40 mm square,
    /// so that each has whole bricks of its inside, one value throughout,
    /// under a stamp on the other.
    fn far_walls() -> Volume {
        const FINE: f32 = 0.25;
        let mut volume = Volume::new(FINE);
        let reach = Vec3::new(40.0, 20.0, 20.0) + Vec3::splat(NARROW_BAND * FINE * 2.0);
        volume.edit_box(-reach, reach, move |position, _| {
            let wall = |middle: f32| {
                let outside =
                    (position - Vec3::new(middle, 0.0, 0.0)).abs() - Vec3::new(14.0, 20.0, 20.0);
                outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0)
            };
            (wall(26.0).min(wall(-26.0)) / FINE).clamp(INSIDE, OUTSIDE)
        });
        tiled(volume)
    }

    /// A stamp on a ball of `radius` about the origin, where the direction
    /// `out` leaves it, facing out.
    fn on_a_ball(radius: f32, out: Vec3, up: Vec3, size: f32, height: f32) -> Placement {
        let out = out.normalize();
        Placement { centre: out * radius, normal: out, up, radius: size, height }
    }

    /// One gesture of one stamp on a body, start to finish.
    fn pressed_on(make: &dyn Fn() -> Volume, alpha: &Alpha, placement: Placement) -> Volume {
        let mut volume = make();
        let mut gesture = StampGesture::new();
        gesture.begin();
        gesture
            .apply(
                BrushScratch::new().settle(&mut volume),
                alpha,
                &placement,
                Symmetry::OFF,
                Vec3::ZERO,
            )
            .expect("a stamp");
        gesture.end();
        volume
    }

    /// One thing done to a gesture.
    #[derive(Debug, Clone, Copy)]
    enum Do {
        Press(Placement),
        /// The gesture ended as it stands and another begun.
        Next,
        /// The gesture given up and another begun.
        Cancel,
    }

    /// The same things done twice from the same start, once passing over
    /// the bricks a press cannot change and once visiting every brick of
    /// its box, and compared after each: the same field to the bit and
    /// stored the same way, and at the end the same undo entry. Returns
    /// how many bricks each visited.
    ///
    /// Of the bricks marked for the remesh, after each and for each of the
    /// two: every brick whose mesh is not what it was is marked, and no
    /// brick is marked whose mesh reads nothing the gesture had changed
    /// before the step nor has changed after it. That is the most there is
    /// to say of a gesture that puts the surface back and lays it again:
    /// both are marked, and what comes to the same is drawn as it was.
    /// That the two mark the same bricks is not a rule, though this
    /// asserted it until issue 356: with no mirror the press that passes
    /// over keeps a copy of what the stamp can reach alone, so a press that
    /// leans out of that copy puts the surface back and copies again, where
    /// the one that visits still has its first box and writes it once.
    fn both_ways(
        make: &dyn Fn() -> Volume,
        alpha: &Alpha,
        steps: &[Do],
        symmetry: Symmetry,
        what: &str,
    ) -> (u64, u64) {
        let (mut passing, mut visiting) = (make(), make());
        let (mut one, mut other) = (StampGesture::new(), StampGesture::new());
        for (volume, gesture) in [(&mut passing, &mut one), (&mut visiting, &mut other)] {
            volume.begin_stroke();
            gesture.begin();
        }
        // What making the body marked is not the gesture's to answer for.
        let mut made = Vec::new();
        passing.take_dirty(&mut made);
        visiting.take_dirty(&mut made);
        let mut drawn = meshes(&passing);
        let mut start = Kept::of(&passing);
        // The voxels of the field each way went to, over every press.
        let mut visited = (0, 0);
        for (index, step) in steps.iter().enumerate() {
            let before = start.boxes(&passing);
            match step {
                Do::Press(placement) => {
                    let centre = Vec3::ZERO;
                    let press = |gesture: &mut StampGesture, volume: &mut Volume, skipping| {
                        let mut scratch = BrushScratch::new();
                        let settled = scratch.settle(volume);
                        gesture.apply_where(settled, alpha, placement, symmetry, centre, skipping)
                    };
                    let (came, passed) = counted(|| press(&mut one, &mut passing, Skipping::On));
                    let (and, all) = counted(|| press(&mut other, &mut visiting, Skipping::Off));
                    visited.0 += passed.visited_in(Grid::Field);
                    visited.1 += all.visited_in(Grid::Field);
                    assert_eq!(
                        came, and,
                        "{what}, step {index}: pressed one way and not the other"
                    );
                }
                Do::Next => {
                    for gesture in [&mut one, &mut other] {
                        gesture.end();
                        gesture.begin();
                    }
                    start = Kept::of(&passing);
                }
                Do::Cancel => {
                    one.put_back(&mut passing, Skipping::On);
                    other.put_back(&mut visiting, Skipping::Off);
                    for gesture in [&mut one, &mut other] {
                        gesture.end();
                        gesture.begin();
                    }
                }
            }
            crate::testing::assert_same_bits(
                &passing,
                &visiting,
                &format!("{what}, after step {index}"),
            );
            let reached = before.with(start.boxes(&passing)).reached();
            // The two are one body, field, mask and paint, so they are drawn
            // the same, and one is meshed for both (issue 195).
            assert!(
                stored_mask(&passing) == stored_mask(&visiting)
                    && painted_cells(&passing, passing.paint())
                        == painted_cells(&visiting, visiting.paint()),
                "{what}, after step {index}: another mask or paint"
            );
            let now = meshes(&passing);
            let ways = [(&mut passing, "passing over"), (&mut visiting, "visiting")];
            for (volume, way) in ways {
                let mut marked = Vec::new();
                volume.take_dirty(&mut marked);
                let what = format!("{what}, step {index}, {way}");
                assert_marked_where_drawn_differently(&drawn, &now, &marked, &what);
                assert_marked_no_more_than(&reached, &marked, &what);
            }
            drawn = now;
        }
        match (passing.end_stroke(), visiting.end_stroke()) {
            (Some(a), Some(b)) => {
                assert_eq!(a.len(), b.len(), "{what}: a different undo entry");
                assert_eq!(a.bytes(), b.bytes(), "{what}: the undo entries differ");
            }
            (None, None) => {}
            (a, b) => panic!(
                "{what}: an undo entry one way and not the other: {} against {}",
                a.is_some(),
                b.is_some()
            ),
        }
        visited
    }

    /// The ball of the drags below, in millimetres, at a voxel of a quarter:
    /// as small as leaves the eight bricks round its middle, 55 voxels to
    /// their far corners, of one value throughout.
    const DRAGGED: f32 = 15.0;

    /// A drag as the application makes one, on the ball where `out` leaves
    /// it: the middle and the facing fixed at the press, the size and the
    /// turn the pointer's. It grows, turns, shrinks, is refused and is
    /// given up.
    fn a_drag(out: Vec3, sign: f32) -> Vec<Do> {
        let press =
            |size: f32, up: Vec3| Do::Press(on_a_ball(DRAGGED, out, up, size, size * 0.35 * sign));
        vec![
            press(0.75, Vec3::Y),
            press(1.5, Vec3::Y),
            // Past what the first copy covers: put back, copied again.
            press(3.75, Vec3::new(0.3, 1.0, 0.2)),
            press(3.9, Vec3::new(1.0, 0.2, -0.4)),
            // Wider than a brick, and the next far back in. With no mirror
            // it changes, on one of the ways out, a brick the next comes
            // nowhere near, which is put back all the same; under a mirror
            // that is [`back_in_from_a_wide_press`].
            press(6.75, Vec3::Y),
            press(1.125, Vec3::Z),
            // The pointer back on the press: refused, the field put back.
            press(0.0, Vec3::Z),
            press(2.25, Vec3::X),
            Do::Next,
            // Another, over the edge of the one before: bricks it left
            // dense, as each stamp of a row finds the last.
            Do::Press(on_a_ball(
                DRAGGED,
                out + Vec3::new(0.05, 0.12, -0.08),
                Vec3::Y,
                2.25,
                0.9 * sign,
            )),
            Do::Cancel,
            press(1.875, Vec3::new(0.0, 1.0, 1.0)),
        ]
    }

    /// The symmetries the drags are under, by how many mirrors.
    fn mirrored(mirrors: usize) -> (Symmetry, &'static str) {
        let once = Symmetry::X;
        let twice = once.with_axis(MirrorAxis::Z, true);
        [
            (Symmetry::OFF, "no mirror"),
            (once, "mirrored in x"),
            (twice, "mirrored in x and z"),
            (twice.with_axis(MirrorAxis::Y, true), "mirrored in all three"),
        ][mirrors]
    }

    /// Two presses more for a mirrored drag, a wide one and then one far back
    /// in, placed so that the wide one changes a brick that neither the small
    /// one nor its twin is over: what is left there is for the press after to
    /// put back, and only what the last press reached says so. Under a mirror
    /// none of the drags' own presses is so placed (seen, with that left out
    /// of [`StampGesture::apply_where`]).
    ///
    /// Here the middle is 17 voxels up Y, which neither mirror turns over,
    /// and the border of the next brick 15 above that. The wide press is
    /// turned so that the image's one blob is straight up from the middle,
    /// and lands over the border. The small one is upright, so that its
    /// square, carried out along a normal that leans up Y, stays clear of it:
    /// at 1.125 mm and turned as the wide one it did not, and nothing was
    /// found. Found with the small one from 0.5 to 1.5 mm and the wide one
    /// from 4.125 to 4.875.
    fn back_in_from_a_wide_press(mirrors: usize) -> (u64, u64) {
        let press = |size: f32, up: Vec3| {
            let out = Vec3::new(-0.45, 0.28, 0.85);
            Do::Press(on_a_ball(DRAGGED, out, up, size, size * 0.35))
        };
        let (symmetry, named) = mirrored(mirrors);
        both_ways(
            &|| ball(0.25, DRAGGED),
            &off_centre(),
            &[press(4.5, Vec3::new(-1.0, 1.0, 0.0)), press(0.75, Vec3::Y)],
            symmetry,
            &format!("a wide press and one far back in, {named}"),
        )
    }

    /// Each drag of `drags` (which way out of the ball, raised or engraved,
    /// and which mirrors, by their places in the three lists here) leaves,
    /// after every press of it, the field that visiting every brick of its
    /// box leaves, to the bit ([`both_ways`]).
    fn drags_both_ways(drags: impl IntoIterator<Item = (usize, usize, usize)>) -> Visited {
        let blob = off_centre();
        let mut visited = Visited::default();
        for (out, sign, mirrors) in drags {
            let out = [Vec3::Z, Vec3::new(1.0, 1.0, 1.0), Vec3::new(-0.3, 0.9, 0.45), Vec3::X][out];
            let sign = [1.0, -1.0][sign];
            let (symmetry, named) = mirrored(mirrors);
            let what = format!("a drag at {out}, sign {sign}, {named}");
            let fine = || ball(0.25, DRAGGED);
            visited.count(both_ways(&fine, &blob, &a_drag(out, sign), symmetry, &what));
        }
        visited
    }

    /// How many bricks the presses of a test passed over, of how many.
    #[derive(Default)]
    struct Visited {
        passed_over: u64,
        of: u64,
    }

    impl Visited {
        fn count(&mut self, (passing, visiting): (u64, u64)) {
            self.passed_over += visiting - passing;
            self.of += visiting;
        }

        fn is_a_small_part(&self) {
            let Self { passed_over, of } = self;
            assert!(
                passed_over * 4 > of * 3,
                "{passed_over} voxels of {of} were passed over: under three in four"
            );
        }
    }

    /// A stamp set down once is, to the bit, the field that a press visiting
    /// every brick of its box leaves, under every mirror, and copies less of
    /// the field than a press that may be dragged on.
    #[test]
    fn a_stamp_set_down_once_is_a_press_and_copies_less() {
        let blob = off_centre();
        for mirrors in 0..4 {
            let (symmetry, named) = mirrored(mirrors);
            // The second nearly on the mirrors, where two twins have a voxel.
            for (out, share) in
                [(Vec3::new(0.5, 1.0, 0.6), 0.4), (Vec3::new(0.06, 1.0, 0.05), -0.3)]
            {
                let placement = on_a_ball(DRAGGED, out, Vec3::X, 3.0, 3.0 * share);
                let (mut once, mut dragged, mut visiting) =
                    (ball(0.25, DRAGGED), ball(0.25, DRAGGED), ball(0.25, DRAGGED));
                let mut scratch = BrushScratch::new();
                let (pressed, copied) = counted(|| {
                    let field = scratch.settle(&mut once);
                    StampGesture::new().press_once(field, &blob, &placement, symmetry, Vec3::ZERO)
                });
                assert_eq!(pressed, Ok(()));
                let mut press = |volume: &mut Volume, skipping| {
                    let mut gesture = StampGesture::new();
                    gesture.begin();
                    let field = scratch.settle(volume);
                    gesture
                        .apply_where(field, &blob, &placement, symmetry, Vec3::ZERO, skipping)
                        .expect("a press that fits");
                };
                let ((), all) = counted(|| press(&mut dragged, Skipping::On));
                press(&mut visiting, Skipping::Off);
                let what = format!("{named}, out {out}");
                crate::testing::assert_same_bits(&once, &visiting, &what);
                assert!(
                    copied.copied_bytes * 4 < all.copied_bytes * 3,
                    "{what}: {copied:?} once and {all:?} of a drag"
                );
            }
        }
    }

    /// With a wall across from it, which only the press's box says how much of
    /// is moved: what is set down once moves as much of it as a press does.
    #[test]
    fn a_stamp_set_down_once_by_a_facing_wall_is_a_press() {
        let rivet = Alpha::built_in(BuiltIn::Rivet);
        let mut moved = 0;
        for gap in [8.0, 12.0, 14.0] {
            let slot = || {
                let mut volume = Volume::new(0.5);
                let reach = Vec3::splat(24.0);
                volume.edit_box(-reach, reach, move |position, _| {
                    let wall = |middle: f32| {
                        let off = (position - Vec3::X * middle).abs() - Vec3::new(4.0, 12.0, 12.0);
                        off.max(Vec3::ZERO).length() + off.max_element().min(0.0)
                    };
                    (wall(-4.0).min(wall(gap + 4.0)) / 0.5).clamp(INSIDE, OUTSIDE)
                });
                volume
            };
            for height in [1.4, -1.4] {
                let placement = Placement {
                    centre: Vec3::ZERO,
                    normal: Vec3::X,
                    up: Vec3::Y,
                    radius: 4.0,
                    height,
                };
                let (mut once, mut scratch) = (slot(), BrushScratch::new());
                let field = scratch.settle(&mut once);
                StampGesture::new()
                    .press_once(field, &rivet, &placement, Symmetry::OFF, Vec3::ZERO)
                    .expect("a stamp");
                let pressed = pressed_on(&slot, &rivet, placement);
                let what = format!("a slot of {gap}, height {height}");
                crate::testing::assert_same_bits(&once, &pressed, &what);
                // The far wall's face, on the stamp's axis.
                let face = (Vec3::X * gap / 0.5).as_ivec3();
                moved += u32::from(pressed.sample_voxel(face) != slot().sample_voxel(face));
            }
        }
        assert!(moved > 0, "no press reached the far wall");
    }

    /// And it copies the bricks it visits, not the box round them: a stamp
    /// that leans has most of its box's corners empty.
    #[test]
    fn a_stamp_set_down_once_copies_what_it_visits() {
        let placement = on_a_ball(DRAGGED, Vec3::ONE, Vec3::Y, 9.0, 1.0);
        let mut volume = ball(0.25, DRAGGED);
        let (mut gesture, mut scratch) = (StampGesture::new(), BrushScratch::new());
        let (pressed, tally) = counted(|| {
            let field = scratch.settle(&mut volume);
            gesture.press_once(field, &off_centre(), &placement, Symmetry::OFF, Vec3::ZERO)
        });
        assert_eq!(pressed, Ok(()));
        let (least, most) = gesture.twins[0].copied;
        let whole = FieldRegion::samples(least, most).expect("a box") as u64 * 4;
        assert!(tally.copied_bytes > 0, "it read nothing");
        assert!(tally.copied_bytes * 6 < whole * 5, "{tally:?}, of a box of {whole}");
    }

    /// The drags the three tests below take between them, `mirrors` each:
    /// from every way out of the ball under none, one and two, raised and
    /// engraved by turns, so that each way out and each mirror is met both
    /// ways. Every pair of the three is among them
    /// ([`the_drags_meet_every_pair`]). Under all three mirrors, eight
    /// stamps a press, a fourth test takes one drag; the 32 drags of
    /// everything at once are
    /// [`every_drag_passes_over_the_bricks_it_cannot_change`], and the
    /// property below draws all of it at random, though none under two
    /// mirrors or three as large as these.
    fn drags_under(mirrors: usize) -> impl Iterator<Item = (usize, usize, usize)> {
        (0..4).map(move |out| (out, (out + mirrors) % 2, mirrors))
    }

    #[test]
    fn the_drags_meet_every_pair() {
        let drags: Vec<_> = (0..3).flat_map(drags_under).collect();
        let pairs = |of: fn(&(usize, usize, usize)) -> (usize, usize)| {
            drags.iter().map(of).collect::<BTreeSet<_>>().len()
        };
        assert_eq!(pairs(|drag| (drag.0, drag.1)), 4 * 2);
        assert_eq!(pairs(|drag| (drag.0, drag.2)), 4 * 3);
        assert_eq!(pairs(|drag| (drag.1, drag.2)), 2 * 3);
    }

    #[test]
    fn a_drag_passes_over_the_bricks_it_cannot_change() {
        drags_both_ways(drags_under(0)).is_a_small_part();
    }

    #[test]
    fn a_mirrored_drag_passes_over_the_bricks_it_cannot_change() {
        let mut visited = drags_both_ways(drags_under(1));
        visited.count(back_in_from_a_wide_press(1));
        visited.is_a_small_part();
    }

    #[test]
    fn a_drag_mirrored_twice_passes_over_the_bricks_it_cannot_change() {
        let mut visited = drags_both_ways(drags_under(2));
        visited.count(back_in_from_a_wide_press(2));
        visited.is_a_small_part();
    }

    /// The largest stamps under all three mirrors: up to 6.75 mm, where the
    /// property below presses none of more than 2 mm. That it visits a
    /// small part is not asked: eight such stamps cover much of the ball, and
    /// it passes over two bricks in three.
    #[test]
    fn a_drag_mirrored_in_all_three_is_the_drag_that_visits_every_brick() {
        drags_both_ways([(2, 0, 3)]);
    }

    /// Every way out of the ball, raised and engraved, under every mirror.
    #[test]
    #[ignore = "an instrument: the 32 drags of which the tests above take 13"]
    fn every_drag_passes_over_the_bricks_it_cannot_change() {
        drags_both_ways((0..32).map(|at| (at / 8, at / 4 % 2, at % 4))).is_a_small_part();
    }

    /// The case the property below failed on while the marks were a voxel
    /// short of `MESH_REACH`, as it shrank: a rivet pressed into the plate
    /// under two mirrors, and another beside it. Its seed draws a smaller
    /// stamp since the property takes a share of the size under two mirrors
    /// (issue 650), and no longer fails on that fault.
    #[test]
    fn two_mirrored_presses_on_a_plate_mark_every_brick_drawn_differently() {
        const SIZE: f32 = 2.428598;
        let press = |x: f32, y: f32, up: Vec3| {
            Do::Press(Placement {
                centre: Vec3::new(x, y, 1.5),
                normal: Vec3::Z,
                up,
                radius: SIZE,
                height: SIZE * 0.83461887,
            })
        };
        both_ways(
            &|| plate_of(0.25, 1.5, 3.0),
            &Alpha::built_in(BuiltIn::Rivet),
            &[
                // Its top along its facing, as a press may come.
                press(0.0, -0.7427539 * 9.0, Vec3::Z * 2.0),
                Do::Next,
                press(0.636679 * 9.0, 0.0, Vec3::Y),
            ],
            Symmetry::X.with_axis(MirrorAxis::Z, true),
            "two presses on a plate",
        );
    }

    /// A press that passes over the bricks it cannot change is the press
    /// that visits every brick of its box where one twin's stamp passes
    /// over another's, and under a mask.
    #[test]
    fn a_press_passes_over_bricks_under_a_mask_and_where_twins_meet() {
        let rivet = Alpha::built_in(BuiltIn::Rivet);
        let mut visited = Visited::default();
        // Twins whose squares overlap across the plane.
        let near_the_plane: Vec<Do> = [0.75, 2.25, 3.375, 1.5]
            .iter()
            .map(|size| {
                let out = Vec3::new(0.06, 0.2, 1.0);
                Do::Press(on_a_ball(DRAGGED, out, Vec3::Y, *size, size * 0.5))
            })
            .collect();
        let fine = || ball(0.25, DRAGGED);
        let overlapping = "twins that overlap";
        visited.count(both_ways(&fine, &rivet, &near_the_plane, Symmetry::X, overlapping));

        // Under a mask over half of it.
        let masked = || {
            let mut volume = ball(0.25, DRAGGED);
            volume.edit_mask(IVec3::splat(-100), IVec3::splat(100), |_, at, _| {
                if at.y < 0.5 { PROTECTED } else { 0 }
            });
            volume
        };
        let drag = a_drag(Vec3::Z, 1.0);
        visited.count(both_ways(&masked, &rivet, &drag, Symmetry::X, "under a mask"));

        // One twin's stamp over the other's, each on a wall facing the
        // other across the plane.
        let facing: Vec<Do> = [1.0, 2.0, 3.0, 1.2]
            .iter()
            .map(|size| {
                Do::Press(Placement {
                    centre: Vec3::new(4.0, 0.5, -0.5),
                    normal: -Vec3::X,
                    up: Vec3::Y,
                    radius: *size,
                    height: size * 0.35,
                })
            })
            .collect();
        let walls = "walls that face each other";
        visited.count(both_ways(&two_walls, &rivet, &facing, Symmetry::X, walls));
        visited.is_a_small_part();
    }

    /// A press whose top points along its normal, or as near as rounding
    /// tells, has axes that are square, and is the press with no top at
    /// all: any direction across the surface, the same each time. Its axes
    /// came out skewed, made of the rounding left when `up` had its part
    /// along the normal taken off, and a press that passes over what the
    /// stamp cannot reach was then another field from one that visits
    /// everything (up to 165,460 voxels, the review of pull request 289).
    #[test]
    fn a_press_with_its_top_along_its_normal_points_any_way_across_the_surface() {
        let rivet = Alpha::built_in(BuiltIn::Rivet);
        const BALL: f32 = 14.0;
        let fine = || ball(0.25, BALL);
        for out in [
            Vec3::new(0.8120007, -0.5831871, -0.023400255),
            Vec3::new(0.3, 0.5, 0.81).normalize(),
            Vec3::new(-0.2, 0.1, 0.97).normalize(),
            Vec3::Z,
        ] {
            let across = out.any_orthonormal_vector();
            let press = |up: Vec3| Placement {
                centre: out * BALL,
                normal: out,
                up,
                radius: 1.0,
                height: 0.35,
            };
            let none = pressed_on(&fine, &rivet, press(Vec3::ZERO));
            for tilt in [0.0_f32, 1.0e-8, 1.0e-7, 1.0e-5, 5.0e-4, 2.0e-3, 0.1] {
                let up = (out + across * tilt) * 3.0;
                let frame = Frame::of(&press(up)).expect("a stamp");
                assert!(frame.is_square(), "{out}, tilted {tilt}: {frame:?}");
                let what = format!("a top tilted {tilt} from the normal {out}");
                both_ways(&fine, &rivet, &[Do::Press(press(up))], Symmetry::OFF, &what);
                both_ways(&fine, &rivet, &[Do::Press(press(up))], Symmetry::X, &what);
                if tilt < LEAST_ACROSS * 0.5 {
                    let turned = pressed_on(&fine, &rivet, press(up));
                    assert_same_field(
                        &turned,
                        &none,
                        &format!("{what}: not the press with no top"),
                    );
                }
            }
            // A top that does lie across the surface is where the image's
            // top goes: the thousandth is not a turn anyone makes.
            let pointed = Frame::of(&press(across)).expect("a stamp");
            assert!(pointed.up.dot(across) > 0.999, "{pointed:?}");
        }
    }

    /// A twin moves nothing outside its own box: two walls further apart than
    /// a box is wide, and a stamp that leans on one, so that the column over
    /// it goes through whole bricks of the other's inside in the other's box.
    /// Those stay solid. They were written with the rim of the wrong copy,
    /// which is the air between the walls.
    #[test]
    fn a_stamp_moves_nothing_of_a_wall_past_its_own_box() {
        let rivet = Alpha::built_in(BuiltIn::Rivet);
        let within = IVec3::new(-68, 56, 0);
        assert_eq!(
            far_walls().brick_fill(BrickCoord::containing(within)),
            Some(INSIDE),
            "the fixture's wall has no tiles"
        );
        let press = |size: f32| Placement {
            centre: Vec3::new(12.0, 0.5, -0.5),
            normal: Vec3::new(-0.85, 0.527, 0.0),
            up: Vec3::Z,
            radius: size,
            height: size * 0.35,
        };
        let mut volume = far_walls();
        let mut gesture = StampGesture::new();
        gesture.begin();
        let mut scratch = BrushScratch::new();
        let settled = scratch.settle(&mut volume);
        gesture.apply(settled, &rivet, &press(4.0), Symmetry::X, Vec3::ZERO).expect("a press");
        for (twin, other) in [(0, 1), (1, 0)] {
            let (twin, other) = (&gesture.twins[twin], &gesture.twins[other]);
            let mirrored = IVec3::new(within.x * twin.centre.x.signum() as i32, within.y, within.z);
            assert!(other.has(mirrored) && !twin.has(mirrored), "the fixture's boxes");
            let along = twin.along_if_over(mirrored.as_vec3() * 0.25, 4.0);
            assert!(along.is_some_and(|along| along > 0.0), "the fixture's column");
            assert_eq!(volume.sample_voxel(mirrored), INSIDE, "a hole in the wall at {mirrored}");
        }
        gesture.end();
        let presses = [Do::Press(press(4.0)), Do::Press(press(3.0))];
        both_ways(&far_walls, &rivet, &presses, Symmetry::X, "walls far apart");
    }

    /// A press that fits the box the last one's copy was taken for, and
    /// reaches where that copy does not, gets a copy that covers it: wider
    /// and lower in the same box, and turned so that its corners are where
    /// its sides were.
    ///
    /// Not a press the application makes, whose drag keeps a stamp's
    /// height the same share of its size, so that it outgrows its box
    /// before it outgrows its copy. One the core is free to be asked for.
    #[test]
    fn a_wider_press_in_the_same_box_gets_a_copy_that_covers_it() {
        let rivet = Alpha::built_in(BuiltIn::Rivet);
        const BALL: f32 = 20.0;
        let fine = || ball(0.25, BALL);
        let at = |up: Vec3, radius: f32, height: f32| {
            Do::Press(Placement { centre: Vec3::Z * BALL, normal: Vec3::Z, up, radius, height })
        };
        // 2 mm and as high: a box of 12.6 mm each way, and a copy of 7 mm
        // round its axis. Then 6 mm and a twelfth as high, which reaches
        // 11.2 mm, inside the box, with its corners 8.8 mm from the axis.
        let wider = [at(Vec3::Y, 2.0, 2.0), at(Vec3::new(1.0, 1.0, 0.0), 6.0, 0.5)];
        both_ways(&fine, &rivet, &wider, Symmetry::OFF, "wider and lower in the same box");
    }

    /// A far face that the stamp's fade reaches, in a brick of its own, is
    /// moved: the brick is under the stamp to the depth its shift comes to
    /// nothing at and not a part of it. A slab 18 voxels through with its
    /// top 0.4 mm under a brick's, so that the far face is in the brick
    /// below, and a stamp whose shift goes 19 voxels down.
    #[test]
    fn a_far_face_in_the_fade_is_moved_though_it_is_in_a_brick_of_its_own() {
        let dome = Alpha::built_in(BuiltIn::Dome);
        let slab = || plate_of(0.25, 4.4, 4.5);
        let before = slab();
        let press = Placement {
            centre: Vec3::new(0.5, -0.5, 4.4),
            normal: Vec3::Z,
            up: Vec3::Y,
            radius: 5.0,
            height: 1.75,
        };
        assert!(
            depth_of(press.height, 0.25) > 4.5,
            "the fixture's stamp stops short of the far face"
        );
        both_ways(
            &slab,
            &dome,
            &[Do::Press(press)],
            Symmetry::OFF,
            "a slab, its far face in the fade",
        );
        // And it is moved, in the brick below: no test of it otherwise.
        let after = pressed_on(&slab, &dome, press);
        let under = IVec3::new(2, -2, -1);
        assert_ne!(
            before.sample_voxel(under).to_bits(),
            after.sample_voxel(under).to_bits(),
            "the far face under the stamp did not move"
        );
    }

    /// What issue 279 was: a stamp at the largest it may be visits a small
    /// part of the bricks of its box, where it visited them all.
    #[test]
    fn the_largest_stamp_visits_few_of_the_bricks_of_its_box() {
        let rivet = Alpha::built_in(BuiltIn::Rivet);
        let voxel = 0.125;
        let radius = largest_radius(voxel, 0.35);
        let mut volume = ball(voxel, 30.0);
        let mut before = Kept::of(&volume);
        let mut gesture = StampGesture::new();
        gesture.begin();
        let placement = on_a_ball(30.0, Vec3::new(0.2, 0.3, 1.0), Vec3::Y, radius, radius * 0.35);
        gesture
            .apply(
                BrushScratch::new().settle(&mut volume),
                &rivet,
                &placement,
                Symmetry::OFF,
                Vec3::ZERO,
            )
            .expect("a stamp");
        gesture.end();
        // One stamp with no mirror is one edit.
        let (covered, visited) = (volume.last_plan().bricks_in_box, volume.last_visited_bricks());
        assert!(covered >= 1000, "the fixture's box is {covered} bricks");
        assert!(visited * 8 < covered, "{visited} of {covered} bricks visited");
        assert!(before.changes(&volume).all_voxels() > 0, "nothing was pressed");
    }

    /// What [`passing_over_bricks_changes_nothing_of_a_press`] draws: up to
    /// three presses of one gesture on a body, and perhaps one more
    /// somewhere else.
    #[derive(Debug, Clone)]
    struct Drawn {
        /// A ball, a thin plate or a slab.
        body: usize,
        out: (f32, f32, f32),
        leans: Vec<(f32, f32, f32)>,
        turns: Vec<(f32, f32, f32)>,
        /// Nought is a top along the facing, one a rounding off it.
        along: Vec<u8>,
        sizes: Vec<f32>,
        shares: Vec<f32>,
        /// Whether the presses share the first one's facing and share.
        one_facing: bool,
        presses: usize,
        mirrors: u8,
        elsewhere: (f32, f32, f32),
        /// A picture white to its very edges, in place of a rivet.
        white: bool,
    }

    /// The rule of [`passing_over_bricks_changes_nothing_of_a_press`], of
    /// one case.
    fn passes_over_nothing_it_changes(drawn: Drawn) -> TestCaseResult {
        let Drawn {
            body,
            out,
            leans,
            turns,
            along,
            sizes,
            shares,
            one_facing,
            presses,
            mirrors,
            elsewhere,
            white,
        } = drawn;
        const BALL: f32 = 14.0;
        let out = Vec3::from(out);
        prop_assume!(out.length() > 0.2);
        // A ball; a plate 3 mm through, which most stamps' fades go
        // through; and a slab whose far face is in a brick of its own.
        let (make, top): (&dyn Fn() -> Volume, f32) = match body {
            0 => (&|| ball(0.25, BALL), 0.0),
            1 => (&|| plate_of(0.25, 1.5, 3.0), 1.5),
            _ => (&|| plate_of(0.25, 4.4, 4.5), 4.4),
        };
        // Where a stamp goes on the body, and which way the body faces
        // there.
        let on = |toward: Vec3| {
            if body == 0 {
                let toward = toward.normalize();
                (toward * BALL, toward)
            } else {
                (Vec3::new(toward.x * 9.0, toward.y * 9.0, top), Vec3::Z)
            }
        };
        let (centre, outward) = on(out);
        let mut symmetry = Symmetry::OFF;
        for (bit, axis) in MirrorAxis::ALL.into_iter().enumerate() {
            symmetry = symmetry.with_axis(axis, mirrors & (1 << bit) != 0);
        }
        // Four and eight stamps, each asked for at every voxel of every
        // box, were nearly all of what the test took, and how many such
        // cases a run drew was what it took by. So under one mirror none
        // is above 4 mm here, under two none above 3 and under three none
        // above 2; up to 6.75 mm there are four drags under one mirror
        // and four under two, and `a_drag_mirrored_in_all_three_...`.
        let share = [1.0, 0.8, 0.6, 0.4][mirrors.count_ones() as usize];
        let sizes: Vec<f32> = sizes.iter().map(|size| size * share).collect();
        let mut steps: Vec<Do> = (0..presses)
            .map(|index| {
                // As the application drags one: the facing and the
                // share of the press. Or each press its own.
                let own = if one_facing { 0 } else { index };
                let facing = (outward + Vec3::from(leans[own])).normalize();
                // Two turns in five are along the facing, or a rounding
                // off it.
                let up = match along[index] {
                    0 => facing * 2.0,
                    1 => facing + Vec3::from(turns[index]) * 1.0e-8,
                    _ => Vec3::from(turns[index]),
                };
                Do::Press(Placement {
                    centre,
                    normal: facing,
                    up,
                    radius: sizes[index],
                    height: sizes[index] * shares[own],
                })
            })
            .collect();
        let elsewhere = Vec3::from(elsewhere);
        if elsewhere.length() > 0.2 {
            let (centre, normal) = on(elsewhere);
            steps.push(Do::Next);
            steps.push(Do::Press(Placement {
                centre,
                normal,
                up: Vec3::Y,
                radius: sizes[0],
                height: sizes[0] * shares[0],
            }));
        }
        // White to its very edges by turns: a rivet is black from 0.85 of
        // its half side, and hides a bound that is short by less.
        let image = if white {
            Alpha::from_heights(2, 2, &[1.0; 4]).expect("a square of heights")
        } else {
            Alpha::built_in(BuiltIn::Rivet)
        };
        both_ways(make, &image, &steps, symmetry, "a press on a body");
        Ok(())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(14))]

        /// Wherever a stamp is pressed on a ball, a plate or a slab,
        /// whichever way it faces and is turned (its top along its facing
        /// among the ways), however large and tall, raised or engraved,
        /// with mirrors or without, pressed once or dragged to another
        /// size, height, facing and turn and then pressed again somewhere
        /// else: passing over what it cannot change leaves the field
        /// visiting everything leaves, to the bit, and the same undo
        /// entry. And after each press, either way, every brick that is
        /// drawn differently is marked for the remesh and none is marked
        /// outside the gesture's boxes ([`both_ways`]).
        ///
        /// Each case meshes the body after every step. Meshing both of the
        /// two was about half of what the test took: a thousand cases with
        /// no mirror took 206 s with it and 111 s without (the harness's own
        /// time in the dev profile, one run each on a laptop). They are held
        /// to be one body before either is meshed, so one mesh serves both.
        #[test]
        fn passing_over_bricks_changes_nothing_of_a_press(
            body in 0_usize..3,
            out in (-1.0_f32..1.0, -1.0_f32..1.0, -1.0_f32..1.0),
            leans in prop::collection::vec((-0.3_f32..0.3, -0.3_f32..0.3, -0.3_f32..0.3), 3),
            turns in prop::collection::vec((-1.0_f32..1.0, -1.0_f32..1.0, -1.0_f32..1.0), 3),
            along in prop::collection::vec(0_u8..5, 3),
            sizes in prop::collection::vec(float_in(0.3..5.0), 3),
            shares in prop::collection::vec(-1.5_f32..1.5, 3),
            one_facing in any::<bool>(),
            presses in 1_usize..=3,
            mirrors in 0_u8..8,
            elsewhere in (-1.0_f32..1.0, -1.0_f32..1.0, -1.0_f32..1.0),
            white in any::<bool>(),
        ) {
            passes_over_nothing_it_changes(Drawn {
                body,
                out,
                leans,
                turns,
                along,
                sizes,
                shares,
                one_facing,
                presses,
                mirrors,
                elsewhere,
                white,
            })?;
        }
    }

    /// Three presses of one gesture as the recorded cases have them, with
    /// no turn, no mirror and nothing pressed elsewhere.
    fn recorded(body: usize, out: (f32, f32, f32), sizes: [f32; 3], shares: [f32; 3]) -> Drawn {
        let none = (0.0, 0.0, 0.0);
        Drawn {
            body,
            out,
            leans: vec![none; 3],
            turns: vec![none; 3],
            along: vec![0; 3],
            sizes: sizes.to_vec(),
            shares: shares.to_vec(),
            one_facing: false,
            presses: 3,
            mirrors: 0,
            elsewhere: none,
            white: false,
        }
    }

    /// The two cases pull request 289 recorded: a press dragged smaller, and
    /// one dragged larger, on a ball. The bricks the last press changed are
    /// put back by the next though it comes nowhere near them.
    #[test]
    fn a_press_dragged_to_another_size_puts_back_the_last() {
        // Each press faced as the ball does there and with no top of its
        // own, which is how a press was drawn then.
        let dragged = |out, sizes, share| Drawn {
            along: vec![2; 3],
            one_facing: true,
            presses: 2,
            ..recorded(0, out, sizes, [share; 3])
        };
        let smaller =
            dragged((-0.59087616, 0.538314, 0.3321947), [4.3656793, 0.3, 0.3], -0.4624076);
        let larger = dragged((0.9101324, 0.0, 0.0), [0.3, 3.2608793, 0.3], 1.311287);
        for drawn in [smaller, larger] {
            passes_over_nothing_it_changes(drawn.clone())
                .unwrap_or_else(|fault| panic!("{drawn:?}: {fault}"));
        }
    }

    /// The three cases of issue 356: a press leaned out of the box of the
    /// last copies again in a box of its own, and marks fewer bricks for the
    /// remesh than one that visits every voxel, none of them drawn
    /// differently.
    #[test]
    fn a_press_leaned_out_of_the_last_marks_what_is_drawn_differently() {
        let none = (0.0, 0.0, 0.0);
        let first = Drawn {
            leans: vec![none, (0.0, 0.27390817, 0.0), none],
            ..recorded(
                1,
                (0.0, 0.935938, 0.0),
                [3.9727356, 3.6474411, 1.574059],
                [0.26419136, 0.0, 0.5243815],
            )
        };
        let second = Drawn {
            leans: vec![none, none, (0.28597027, 0.0, -0.27629393)],
            ..recorded(
                1,
                (0.0, 0.0, -0.75325286),
                [4.969305, 0.3, 3.570951],
                [0.55302787, 0.0, 0.059534047],
            )
        };
        let third = Drawn {
            leans: vec![none, (0.12682723, 0.0, 0.0), (-0.060308103, 0.0, 0.0)],
            ..recorded(
                0,
                (-0.49685976, -0.97157806, -0.5633463),
                [0.3, 2.310633, 4.6331763],
                [0.0, 1.3195056, -0.04057832],
            )
        };
        for drawn in [first, second, third] {
            passes_over_nothing_it_changes(drawn.clone())
                .unwrap_or_else(|fault| panic!("{drawn:?}: {fault}"));
        }
    }

    /// However many stamps come near a brick, no voxel under any of them is
    /// left unvisited: past the most that are asked one by one, all of the
    /// brick is visited (issue 672).
    #[test]
    fn no_voxel_under_the_last_of_many_stamps_is_left() {
        // A small stamp on each of the lines of a brick's floor in turn.
        let stamps: Vec<Prism> = (0..20)
            .map(|at| Prism {
                centre: Vec3::new(4.0, 1.0 + at as f32, 4.0) * VOXEL,
                right: Vec3::X,
                up: Vec3::Y,
                normal: Vec3::Z,
                radius: 0.4 * VOXEL,
                depth: 0.4 * VOXEL,
            })
            .collect();
        for many in 1..=stamps.len() {
            let mut lines = [0_u32; BRICK_DIM * BRICK_DIM];
            let brick = BrickCoord::new(0, 0, 0);
            leave_what_no_stamp_is_over(&stamps[..many], brick, &mut lines, VOXEL);
            for (at, stamp) in stamps[..many].iter().enumerate() {
                let voxel = (stamp.centre / VOXEL).round().as_ivec3().as_usizevec3();
                let left = lines[voxel.y + voxel.z * BRICK_DIM] & (1 << voxel.x) != 0;
                assert!(!left, "of {many} stamps, the middle of number {at} is not visited");
            }
        }
        let mut lines = [0_u32; BRICK_DIM * BRICK_DIM];
        leave_what_no_stamp_is_over(&stamps[..1], BrickCoord::new(0, 0, 0), &mut lines, VOXEL);
        assert!(lines.iter().any(|line| *line != 0), "one stamp leaves nothing unvisited");
    }

    /// How far across a square, and as often as not by its side: a bound is
    /// shortest at the corners, where a point drawn evenly hardly ever is.
    fn part_across() -> impl Strategy<Value = f32> {
        prop_oneof![2 => -1.0_f32..1.0, 1 => Just(-0.99), 1 => Just(0.99)]
    }

    proptest! {
        /// A voxel under a stamp is in no range, and at no place of a line,
        /// that is said to have none: asked of the stamp's own bounds, up to
        /// its very edge. The presses above cannot tell a bound that is short
        /// by a fifth, since a rivet is black from 0.85 of its half side.
        #[test]
        fn a_voxel_under_a_stamp_is_never_said_not_to_be(
            centre in (-8.0_f32..8.0, -8.0_f32..8.0, -8.0_f32..8.0),
            normal in (-1.0_f32..1.0, -1.0_f32..1.0, -1.0_f32..1.0),
            up in (-1.0_f32..1.0, -1.0_f32..1.0, -1.0_f32..1.0),
            radius in 1.0_f32..30.0,
            depth in 0.0_f32..20.0,
            at in (part_across(), part_across(), 0.0_f32..1.0),
            before in (0_i32..4, 0_i32..4, 0_i32..4),
            after in (0_i32..4, 0_i32..4, 0_i32..4),
            place in 0_i32..BRICK_DIM as i32,
        ) {
            let normal = Vec3::from(normal);
            prop_assume!(normal.length() > 0.2);
            let (centre, up) = (Vec3::from(centre), Vec3::from(up));
            let frame = Frame::of(&Placement { centre, normal, up, radius, height: 1.0 });
            let Frame { centre, normal, right, up } = frame.expect("a frame");
            let prism = Prism { centre, right, up, normal, radius, depth };
            let point = centre
                + right * (at.0 * radius)
                + up * (at.1 * radius)
                + normal * (at.2 * 12.0 - depth);
            let voxel = (point / VOXEL).round().as_ivec3();
            let offset = voxel.as_vec3() * VOXEL - centre;
            prop_assume!(offset.dot(right).abs().max(offset.dot(up).abs()) < radius);
            prop_assume!(offset.dot(normal) > -depth);

            let (lo, hi) = (voxel - IVec3::from(before), voxel + IVec3::from(after));
            prop_assert!(prism.over(lo, hi, VOXEL), "{voxel} of {lo} to {hi}");
            let line = prism.along_line(voxel - IVec3::X * place, VOXEL);
            prop_assert!(line & (1 << place) != 0, "{voxel}, {place} along {line:032b}");
            let (least, most) = swept(&prism, lo, hi, VOXEL);
            prop_assert!(
                voxel.cmpge(least).all() && voxel.cmple(most).all(),
                "{voxel} is not in what is swept, {least} to {most}"
            );
        }

        /// Everything a press writes is in the box it asks for, and what each
        /// reads in the copy as it is padded: asked of the arithmetic, up to the
        /// corners of the square, since a box that is short is short for the
        /// press that visits all of it as well, and the presses above compare
        /// the two. At `at` across the square and up it, and at `up` of the way
        /// from where the shift comes to nothing to a band over the top.
        #[test]
        fn what_a_press_writes_and_reads_is_in_what_it_asks_for(
            at in (part_across(), part_across()),
            up in prop_oneof![2 => 0.0_f32..=1.0, 1 => Just(0.0_f32), 1 => Just(1.0)],
            normal in (-1.0_f32..1.0, -1.0_f32..1.0, -1.0_f32..1.0),
            radius in prop_oneof![0.5_f32..3.0, 0.5_f32..20.0],
            height in -10.0_f32..10.0,
            voxel in (-40_i32..40, -40_i32..40, -40_i32..40),
            level in 0.0_f32..=1.0,
        ) {
            let normal = Vec3::from(normal);
            prop_assume!(normal.length() > 0.2);
            let normal = normal.normalize();
            let band = (NARROW_BAND + 1.0) * VOXEL;
            let depth = depth_of(height, VOXEL);
            prop_assert!(near(-depth, height, band, VOXEL) < 1.0e-5, "shifted at {depth} deep");

            // Down to where nothing is shifted, up to a band over the top.
            let along = -depth + up * (depth + height.max(0.0) + band);
            let off = Vec3::new(at.0 * radius, at.1 * radius, along).length();
            let reach = reach_of(radius, height.abs(), VOXEL);
            prop_assert!(off <= reach, "{off} from the middle, and the box is {reach}");

            // The eight voxels a read is made of, as the copy is asked for them.
            let voxel = IVec3::from(voxel);
            let from = voxel.as_vec3() - normal * (height * level / VOXEL);
            let low = from.floor().as_ivec3();
            let reads = IVec3::splat(reads_of(height.abs(), VOXEL));
            prop_assert!(
                low.cmpge(voxel - reads).all() && (low + 1).cmple(voxel + reads).all(),
                "{voxel} reads at {from}, past {reads}"
            );
        }
    }

    /// The rule of [`the_largest_radius_is_lockable_anywhere`], of one stamp.
    fn the_largest_is_lockable(
        voxel_size: f32,
        share: f32,
        centre: Vec3,
        mirrored: bool,
    ) -> TestCaseResult {
        let volume = Volume::new(voxel_size);
        let centres =
            if mirrored { vec![centre, centre * Vec3::new(-1.0, 1.0, 1.0)] } else { vec![centre] };
        let locks = |radius: f32| {
            let lift = (radius * share).abs();
            let reach = reach_of(radius, lift, voxel_size);
            let needed: Vec<(IVec3, IVec3)> = centres
                .iter()
                .map(|centre| {
                    volume.voxel_bounds(*centre - Vec3::splat(reach), *centre + Vec3::splat(reach))
                })
                .collect();
            Locks::of(&volume, &centres, &needed, reach, lift).map(|locks| {
                locks
                    .boxes
                    .iter()
                    .all(|(lo, hi)| FieldRegion::holds(*lo - locks.pad, *hi + locks.pad))
            })
        };
        let largest = largest_radius(voxel_size, share);
        prop_assert_eq!(locks(largest).ok(), Some(true), "the largest is {}", largest);
        prop_assert!(
            locks(largest * 1.05 + 2.0 * voxel_size).is_err(),
            "past the largest, {}, a stamp is still pressed",
            largest
        );
        Ok(())
    }

    proptest! {
        /// Wherever a stamp is, however fine the body, however high the
        /// stamp for its width and whichever way it is pressed, with a
        /// mirror or without: at the largest radius its copies are ones
        /// that can be taken, and a twentieth larger and two voxels they
        /// are not.
        #[test]
        fn the_largest_radius_is_lockable_anywhere(
            voxel_size in float_in(0.05..1.0),
            share in -2.0_f32..2.0,
            centre in (-80.0_f32..80.0, -80.0_f32..80.0, -80.0_f32..80.0),
            mirrored in any::<bool>(),
        ) {
            the_largest_is_lockable(voxel_size, share, Vec3::from(centre), mirrored)?;
        }
    }

    /// The case that pull request 280 recorded: a deep engraving on the
    /// finest body.
    #[test]
    fn the_largest_deep_engraving_on_a_fine_body_is_lockable() {
        the_largest_is_lockable(0.05, -1.3665589, Vec3::ZERO, false).unwrap();
    }

    /// Issue 438: a gesture presses at each of a symmetry's places once,
    /// each copy's frame the old loop's to the bit, in its order: under one
    /// mirror, three and six round Y, and the first half of the old loop
    /// under sixteen round Y with three mirrors.
    #[test]
    fn a_gesture_presses_at_each_place_once() {
        use crate::brush::symmetry_frames::symmetry_tests::{old_twins, roads_symmetries};
        let rivet = Alpha::built_in(BuiltIn::Rivet);
        let placement = on_top(3.1, 2.3, 1.5, 0.5);
        let frame = Frame::of(&placement).expect("a frame");
        let bits = |frame: &Frame| {
            [frame.centre, frame.normal, frame.right, frame.up]
                .map(|way| way.to_array().map(f32::to_bits))
        };
        for (name, symmetry) in roads_symmetries() {
            let mut volume = block();
            let mut gesture = StampGesture::new();
            gesture.begin();
            gesture
                .apply(
                    BrushScratch::new().settle(&mut volume),
                    &rivet,
                    &placement,
                    symmetry,
                    Vec3::ZERO,
                )
                .expect("a stamp");
            assert_eq!(gesture.count, symmetry.twins(Vec3::ZERO).len(), "{name}");
            let old = old_twins(symmetry, Vec3::ZERO);
            for (index, twin) in gesture.twins[..gesture.count].iter().enumerate() {
                let was = if index == 0 { frame } else { frame.flipped(old[index]) };
                let now = Frame {
                    centre: twin.centre,
                    normal: twin.normal,
                    right: twin.right,
                    up: twin.up,
                };
                assert_eq!(bits(&now), bits(&was), "{name}: copy {index}");
            }
            gesture.end();
        }
    }
}
