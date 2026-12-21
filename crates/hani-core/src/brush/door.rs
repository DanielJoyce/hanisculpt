// SPDX-License-Identifier: AGPL-3.0-only

//! The door every writer of the field goes through before it writes, and
//! the one rule for how hard a stamp bites (issue 430).
//!
//! **The door.** A stamp of Smooth laid by frames keeps its wider move back
//! for the frame's end (`brush/reach/frame.rs`), against the field as the
//! stamps left it. Anything else that writes the field first leaves the kept
//! stamps of a field that is no longer there. So every writer ends the frame
//! before it writes, with [`BrushScratch::finish_frame`]: the classic six and
//! a brush of several actions inside their stamp, since they hold the
//! scratch already, and a layer inside its stamp for the same reason. Move
//! and the press hold no scratch: they are given the field only as a
//! [`Writable`], which nothing but [`BrushScratch::settle`] makes, so a call
//! that has not settled a scratch does not compile; which scratch is the
//! caller's to get right, and the application's callers all pass the one it
//! strokes with. Until issue 430 the layer, Move and the press wrote over a
//! frame Smooth had not finished, and the frame's end then dropped its
//! stamps without a word: up to 2.5 voxels of 12,000 across a ball's top,
//! against the same stroke with the frame ended by hand
//! (`reach/door_tests.rs`). An insert's join (`solid::Join`) takes a bare
//! field, for its callers that hold no stroke; the application's insert
//! settles the scratch it strokes with and joins through what it is given.
//!
//! Every other writer of the field (an undo, a merge, a cut, an import, the
//! transform) is the application's, between gestures, and the application
//! ends the frame on every way out of a stroke. A frame that meets a field
//! written since anyway is a fault, which a debug build stops at.
//!
//! **The gain.** Strength times pressure, held to `0..=1`: [`gain`], asked by
//! every writer that weighs a stamp by its strength, and by Smooth all over
//! at a pressure of 1. Four rules stood before it (none, none, at most 1,
//! and 0 to 1), a fifth for Move and a sixth, the same as the fourth, for
//! Smooth all over.

use std::ops::{Deref, DerefMut};

use super::BrushScratch;
use crate::volume::Volume;

/// How hard a stamp bites: its brush's strength times its pressure, held to
/// `0..=1`, and nothing for a number that is not one.
///
/// Nothing the application sends goes past 1 (the slider stops at 0.80 and
/// the pressure at 1; Move's own strength is 1 and the mask's at most 1);
/// a weight past 1 is past what a stamp may do (the head of `brush.rs`).
#[inline]
pub(crate) fn gain(strength: f32, pressure: f32) -> f32 {
    let gain = strength * pressure;
    // `clamp` keeps a NaN: one comes out as nothing here.
    if gain.is_nan() { 0.0 } else { gain.clamp(0.0, 1.0) }
}

/// The field of a body with no stamp of Smooth held over it: what Move and
/// the press write through. Made only by [`BrushScratch::settle`], which
/// ends the frame first, and holding that scratch while it lives, so no
/// stamp of Smooth can be kept back between the two.
pub struct Writable<'a> {
    volume: &'a mut Volume,
}

impl BrushScratch {
    /// The door: end the frame (`finish_frame`), and hand back the field to
    /// write.
    pub fn settle<'a>(&'a mut self, volume: &'a mut Volume) -> Writable<'a> {
        self.finish_frame(volume);
        Writable { volume }
    }
}

impl Deref for Writable<'_> {
    type Target = Volume;

    fn deref(&self) -> &Volume {
        self.volume
    }
}

impl DerefMut for Writable<'_> {
    fn deref_mut(&mut self) -> &mut Volume {
        self.volume
    }
}
