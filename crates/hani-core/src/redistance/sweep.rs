// SPDX-License-Identifier: AGPL-3.0-only

//! The sweeps of [`crate::Volume::redistance`], over the voxels that can
//! still move and no others (issue 687).
//!
//! What a voxel is worked out to be depends on its six face neighbours and on
//! nothing else ([`godunov`] of the nearer one along each axis), and it is
//! written only when that is less than it holds. So a voxel whose six
//! neighbours are what they were when it was last worked out comes out as it
//! did then, which is no less than it holds: working it out again writes
//! nothing. The pass worked out all 32,768 voxels of a brick in every sweep of
//! every round, and on a turned ball of 30 mm 90 in 100 of its time on one
//! thread went on that (measured, issue 687).
//!
//! Here each brick keeps a bit for each voxel that has to be worked out
//! ([`Marks`]). Lowering a voxel sets the bits of its neighbours, those in the
//! next brick too, and working a voxel out clears its own. **The voxels that
//! are left are gone to in the order all of them were**, a line at a time with
//! a voxel that is marked ahead in the same line gone to in the same sweep, so
//! the field that comes out is the same to the bit. The order is what decides
//! the last bits: do not change it without saying so.

use super::{SETTLED, SWEEPS, keep_sign};
use crate::apron::ApronBuffer;
use crate::brick::{APRON_DIM, APRON_VOXELS, BRICK_DIM, Brick, apron_index};
use crate::volume::{Bits, NO_BITS, voxels};

/// The six directions a voxel has a face neighbour in, as steps of a brick.
/// A direction and its opposite are a pair, so `face ^ 1` is the way back.
pub(super) const FACES: [glam::IVec3; 6] = [
    glam::IVec3::NEG_X,
    glam::IVec3::X,
    glam::IVec3::NEG_Y,
    glam::IVec3::Y,
    glam::IVec3::NEG_Z,
    glam::IVec3::Z,
];

/// The same six as steps in an apron's samples, less and more of each axis.
const STEPS: [usize; 3] = [1, APRON_DIM, APRON_DIM * APRON_DIM];

const LAST: usize = BRICK_DIM - 1;

/// How much nearer the surface than a voxel its neighbour may be left out.
///
/// A neighbour's value goes into [`godunov`] only while the answer comes out
/// above it, so one that holds less than `v` already cannot be lowered by a
/// neighbour that has come down to `v`. That is arithmetic without rounding.
/// This is the room for rounding: a hundredth of a voxel, where a value of
/// three at most carries an error of under a millionth.
const ROUNDING: f32 = 0.01;

/// One face of a brick: a bit a voxel, in 32 lines.
type Face = [u32; BRICK_DIM];

/// The voxels of a brick, and of the faces next to it, that have to be worked
/// out because a neighbour of theirs has moved.
#[derive(Clone)]
pub(super) struct Marks {
    pub(super) own: Bits,
    /// Those of the six bricks beside it, by [`FACES`].
    pub(super) beyond: [Face; 6],
}

impl Marks {
    pub(super) const NONE: Marks = Marks { own: NO_BITS, beyond: [[0; BRICK_DIM]; 6] };

    /// Mark the neighbours of voxel `(x, y, z)` that `which` says yes to, by
    /// direction.
    #[inline(always)]
    pub(super) fn around(
        &mut self,
        (x, y, z): (usize, usize, usize),
        which: impl Fn(usize) -> bool,
    ) {
        let line = y + z * BRICK_DIM;
        if which(0) {
            if x > 0 { self.own[line] |= 1 << (x - 1) } else { self.beyond[0][z] |= 1 << y }
        }
        if which(1) {
            if x < LAST { self.own[line] |= 1 << (x + 1) } else { self.beyond[1][z] |= 1 << y }
        }
        if which(2) {
            if y > 0 { self.own[line - 1] |= 1 << x } else { self.beyond[2][z] |= 1 << x }
        }
        if which(3) {
            if y < LAST { self.own[line + 1] |= 1 << x } else { self.beyond[3][z] |= 1 << x }
        }
        if which(4) {
            if z > 0 { self.own[line - BRICK_DIM] |= 1 << x } else { self.beyond[4][y] |= 1 << x }
        }
        if which(5) {
            if z < LAST {
                self.own[line + BRICK_DIM] |= 1 << x;
            } else {
                self.beyond[5][y] |= 1 << x;
            }
        }
    }
}

/// Take into a brick's marks what the brick on the other side of a face
/// marked beyond itself, `face` being the way from that brick to this one.
pub(super) fn take_in(own: &mut Bits, face: usize, theirs: &Face) {
    for (row, bits) in theirs.iter().enumerate() {
        match face {
            0 | 1 => {
                let x = if face == 0 { LAST } else { 0 };
                for y in 0..BRICK_DIM {
                    own[y + row * BRICK_DIM] |= (bits >> y & 1) << x;
                }
            }
            2 => own[LAST + row * BRICK_DIM] |= bits,
            3 => own[row * BRICK_DIM] |= bits,
            4 => own[row + LAST * BRICK_DIM] |= bits,
            _ => own[row] |= bits,
        }
    }
}

/// A voxel to be written: its index in the brick, and what it is to hold.
pub(super) type Written = (u16, f32);

/// What the sweeps of one brick came to.
pub(super) struct Solved {
    pub(super) written: Vec<Written>,
    /// What is still to be worked out here, and what is now to be beside it.
    pub(super) marks: Marks,
    /// How many voxels moved by more than [`SETTLED`].
    pub(super) moved: usize,
    /// How many sweeps it took, for the tests.
    #[cfg(test)]
    pub(super) sweeps: usize,
    /// How many voxels were worked out.
    pub(super) visited: usize,
}

/// Sweep one brick until nothing in it moves: `brick`, whose apron is in
/// `apron`, going to the voxels in `own`. The apron is left as magnitudes.
pub(super) fn solve(
    brick: &Brick,
    own: &Bits,
    apron: &mut ApronBuffer,
    stop_when_settled: bool,
) -> Solved {
    let grid = apron.samples_mut();
    for value in grid.iter_mut() {
        *value = value.abs();
    }

    let mut marks = Marks { own: *own, ..Marks::NONE };
    let mut lowered = NO_BITS;
    let mut visited = 0;
    #[cfg(test)]
    let mut sweeps = 0;
    for sweep in 0..SWEEPS {
        #[cfg(test)]
        {
            sweeps += 1;
        }
        if sweep_once(grid, &mut marks, &mut lowered, &mut visited, sweep) == 0 && stop_when_settled
        {
            break;
        }
    }

    let mut moved = 0;
    let written = voxels(&lowered)
        .map(|index| {
            let (x, y, z) = super::unindex(index);
            let was = brick.get(x, y, z);
            let now = keep_sign(was, grid[apron_index(x + 1, y + 1, z + 1)]);
            if (now - was).abs() > SETTLED {
                moved += 1;
            }
            (index as u16, now)
        })
        .collect();
    Solved {
        written,
        marks,
        moved,
        #[cfg(test)]
        sweeps,
        visited,
    }
}

/// One Godunov sweep in one of the eight diagonal directions, over the
/// magnitudes of an apron.
///
/// Monotone DECREASING, which is what makes eight sweeps enough: every voxel
/// starts at the band's end except the interface seeds, and information flows
/// outward from them. The first version updated in place from the existing
/// values and could only ever lower them, so it could not repair a field whose
/// distances were too SMALL -- which is precisely the drift this pass exists to
/// remove.
///
/// Returns how many voxels it lowered by more than [`SETTLED`]. A sweep that
/// lowered none is a fixed point of the update, and because the update takes
/// the nearer of BOTH neighbours on each axis it does not depend on the
/// direction being swept -- so no other of the eight directions could lower one
/// either, and the remaining sweeps are work with a known-empty result.
fn sweep_once(
    grid: &mut [f32; APRON_VOXELS],
    marks: &mut Marks,
    lowered: &mut Bits,
    visited: &mut usize,
    sweep: usize,
) -> usize {
    let (back_x, back_y, back_z) = (sweep & 1 != 0, sweep & 2 != 0, sweep & 4 != 0);
    let mut count = 0;

    for step_z in 0..BRICK_DIM {
        let z = if back_z { LAST - step_z } else { step_z };
        for step_y in 0..BRICK_DIM {
            let y = if back_y { LAST - step_y } else { step_y };
            let line = y + z * BRICK_DIM;
            // The voxels of the line this sweep has not come to yet. What is
            // marked among them on the way is gone to on the way.
            let mut ahead = u32::MAX;
            loop {
                let left = marks.own[line] & ahead;
                if left == 0 {
                    break;
                }
                let x = if back_x { left.ilog2() as usize } else { left.trailing_zeros() as usize };
                let bit = 1u32 << x;
                ahead = if back_x { bit - 1 } else { !(bit | (bit - 1)) };
                marks.own[line] &= !bit;
                *visited += 1;

                let at = apron_index(x + 1, y + 1, z + 1);
                let [a, b, c] = STEPS.map(|step| grid[at - step].min(grid[at + step]));
                let candidate = godunov(a, b, c);
                let was = grid[at];
                if candidate < was {
                    // Counted against a tolerance rather than exactly. The
                    // update is a square root of a quotient, so a settled
                    // voxel goes on shedding fractions of an ULP for ever and
                    // an exact `<` finds the field still moving after any
                    // number of sweeps.
                    if was - candidate > SETTLED {
                        count += 1;
                    }
                    grid[at] = candidate;
                    lowered[line] |= bit;
                    marks.around((x, y, z), |face| {
                        let step = STEPS[face / 2];
                        let beside = if face % 2 == 0 { at - step } else { at + step };
                        grid[beside] > candidate - ROUNDING
                    });
                }
            }
        }
    }
    count
}

/// The Godunov solution of `|grad d| = 1` from three upwind neighbours.
///
/// Distances are in VOXELS here, so the grid spacing is one and drops out of
/// the arithmetic. Solve with one neighbour, then two, then three, taking the
/// first that stays consistent -- a candidate is only valid while it is at
/// least as large as every neighbour it was built from.
pub(crate) fn godunov(a: f32, b: f32, c: f32) -> f32 {
    let (low, high) = (a.min(b), a.max(b));
    let (first, second, third) = (low.min(c), low.max(high.min(c)), high.max(c));

    if !first.is_finite() {
        return f32::INFINITY;
    }
    let one = first + 1.0;
    if one <= second || !second.is_finite() {
        return one;
    }
    // Two neighbours: (d-a)^2 + (d-b)^2 = 1.
    let sum = first + second;
    let discriminant = 2.0 - (first - second) * (first - second);
    if discriminant < 0.0 {
        return one;
    }
    let two = 0.5 * (sum + discriminant.sqrt());
    if two <= third || !third.is_finite() {
        return two;
    }
    // Three: (d-a)^2 + (d-b)^2 + (d-c)^2 = 1.
    let sum3 = first + second + third;
    let squares = first * first + second * second + third * third;
    let discriminant3 = sum3 * sum3 - 3.0 * (squares - 1.0);
    if discriminant3 < 0.0 {
        return two;
    }
    (sum3 + discriminant3.sqrt()) / 3.0
}
