// SPDX-License-Identifier: AGPL-3.0-only

//! Whether a brick of a stamp's box can be left out: one verdict, asked by
//! the classic brushes (`classic.rs`), a compound brush (`compound.rs`) and
//! a compound brush's layer (`compound/layer.rs`).
//!
//! A stamp's box is a cube and its brush a ball, and inside the ball most of
//! a large brush's box is deep interior or empty space. [`Stamped::of`] says
//! of each brick, from its [`BrickPreview`], that nothing in it can change
//! ([`BrickVerdict::Skip`]), that it is done in full ([`BrickVerdict::Whole`]),
//! or that it holds an end of the band the brush leaves alone, so only the
//! part of it near a neighbour holding something else can change
//! ([`BrickVerdict::OnlyNearDifferentNeighbours`]). In order:
//!
//! 1. A brick under a mask that protects all of it is left out: the mask
//!    kills the write, so nothing can reach in.
//! 2. A brick out of the stamp's reach from the nearer end of its step is
//!    left out: a voxel out of reach gets its own value back.
//! 3. A brick holding an end of the band that the brush leaves alone is done
//!    only near its different neighbours.
//! 4. A brick holding one value, of a brush that does nothing but blend
//!    toward a plane, is left out where the plane is beyond that value
//!    across the whole brick ([`blend_toward_plane_clamps_back`]). Not for
//!    a layer (`compound/layer.rs` says why).
//!
//! A layer writes a voxel only where a stamp gives it more than any stamp
//! before it, so a voxel left out is one whose weight is not kept: its rule 3
//! is asked with how far the widest stamp of the stroke reads, and not this
//! one (`near` in `compound/layer.rs`). It had a rule of its own besides, that a
//! brick it had covered was done in full. That could not do what it was for,
//! since the voxels left out were left out before the brick was covered (issue
//! 565). Without it a layer that smooths may differ from the oracle by the last
//! bits of a float: 62 to 306 voxels of one stroke in a hundred, by 4.8e-7 of a
//! voxel at the most, measured in the review of pull request 863. Smooth by itself
//! may by more where the size of its dabs changes, by up to 0.12 of a voxel in one
//! stroke in ten of twelve dabs and two in a thousand of one or two (issue 887):
//! the blur is made again round the bricks a dab wrote, which are fewer with bricks
//! left out, and a voxel further off keeps the width of the dab before. Each is
//! smoothed either way.
//!
//! Each rule holds for any weight in `0..=1`, so a mask that scales the
//! weight leaves every one of them true. What a brush leaves alone is asked
//! of the brush, once a stamp. The same answer said of a voxel is
//! [`Stamped::settled`].

use contracts::debug_requires;
use glam::Vec3;

use super::blur::Blur;
use crate::brick::{INSIDE, OUTSIDE};
use crate::mask::PROTECTED;
use crate::volume::{BrickPreview, BrickVerdict, Settled};

/// Whether a stamp may leave out the bricks it can prove it would not change.
///
/// Two spellings of one operation, which is the shape that goes quietly wrong,
/// so they are pinned against each other by a test rather than trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Skipping {
    On,
    Off,
}

/// Which ends of the band a brush leaves alone: a brick holding that value
/// throughout is handed it back by the brush, whatever the weight and
/// wherever in the brick the brush reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Alone {
    pub inside: bool,
    pub outside: bool,
}

impl Alone {
    #[cfg(test)]
    const NEITHER: Alone = Alone { inside: false, outside: false };

    /// Whether a brick holding `value` throughout is left as it is.
    fn leaves(self, value: f32) -> bool {
        (value == INSIDE && self.inside) || (value == OUTSIDE && self.outside)
    }
}

/// The plane a brush blends toward, given only for a brush that does nothing
/// else: Clay and Flatten, and a compound brush that only levels, set down
/// with build-up on.
#[derive(Debug, Clone, Copy)]
pub(super) struct Plane {
    pub point: Vec3,
    pub normal: Vec3,
}

/// What one stamp's verdict on a brick is made from.
#[derive(Clone, Copy)]
pub(super) struct Stamped<'a> {
    /// [`Skipping::Off`] takes every brick whole: what the skipping is held
    /// to by its tests.
    pub skipping: Skipping,
    pub voxel_size: f32,
    /// The two ends of the stamp's step: the same point twice for a stamp
    /// set down once, the last stamp and this one for a layer's line.
    pub ends: [Vec3; 2],
    /// How far from the nearer end anything can change, in world units.
    pub reach: f32,
    pub alone: Alone,
    /// See [`Plane`].
    pub plane: Option<Plane>,
    /// What a brush that smooths goes toward: it leaves an end of the band
    /// alone only where the blur is past that end too.
    pub blur: Option<&'a Blur<'a>>,
    /// Whether it is a stamp of a layer.
    pub layer: bool,
}

impl Stamped<'_> {
    /// The verdict on one brick: see the module documentation.
    #[debug_requires(self.voxel_size > 0.0, "a voxel has a size")]
    pub fn of(&self, preview: &BrickPreview) -> BrickVerdict {
        if self.skipping == Skipping::Off {
            return BrickVerdict::Whole;
        }
        // Resolved protection, so this fires on a Mask All rather than in
        // spite of one.
        if preview.mask == Some(PROTECTED) {
            return BrickVerdict::Skip;
        }
        // Grown by a voxel so this is a bound on the per voxel test rather
        // than a race with the last bit of its rounding.
        let slack = Vec3::splat(self.voxel_size);
        let box_min = preview.lo.as_vec3() * self.voxel_size - slack;
        let box_max = preview.hi.as_vec3() * self.voxel_size + slack;
        let off = |end: Vec3| end.clamp(box_min, box_max).distance(end);
        let [one, other] = self.ends;
        if off(one).min(off(other)) >= self.reach {
            return BrickVerdict::Skip;
        }
        if let (Some(value), Some(blur)) = (preview.uniform, self.blur)
            && !blur.past(value, preview.lo, preview.hi)
        {
            return BrickVerdict::Whole;
        }
        match preview.uniform {
            Some(value) if self.alone.leaves(value) => BrickVerdict::OnlyNearDifferentNeighbours,
            // Not `OnlyNearDifferentNeighbours`: a blend toward a plane reads
            // the voxel it writes and nothing else, so no neighbour can reach
            // in, and the whole box is provably left alone rather than all
            // but a rim of it.
            Some(value)
                if self.plane.is_some_and(|plane| {
                    blend_toward_plane_clamps_back(
                        value,
                        box_min,
                        box_max,
                        plane.point,
                        plane.normal,
                        self.voxel_size,
                    )
                }) =>
            {
                BrickVerdict::Skip
            }
            _ => BrickVerdict::Whole,
        }
    }

    /// What [`Self::of`] says of a brick holding one value, said of a voxel:
    /// wherever everything the stamp can read holds an end of the band the
    /// brush leaves alone, the voxel is not visited (`volume/settled.rs`).
    /// Nothing with the skipping off. For a layer, whose bricks are not all the
    /// field it reads from, no more than the ball round its step.
    #[debug_requires(
        self.layer || self.ends[0] == self.ends[1],
        "a stamp set down once has one centre"
    )]
    pub fn settled(&self) -> Settled {
        if self.skipping == Skipping::Off {
            return Settled::NONE;
        }
        if self.layer {
            let [one, other] = self.ends;
            return Settled::NONE.inside_ball((one + other) * 0.5, self.reach);
        }
        // Of a brush that smooths the blur says it, a run of voxels at a time
        // (`runs.rs`).
        let of = |end: bool| end && self.blur.is_none();
        Settled::ends(of(self.alone.inside), of(self.alone.outside))
            .inside_ball(self.ends[0], self.reach)
    }
}

/// Clay and Flatten blend toward a plane, and so can be proved to clamp
/// straight back to `value` everywhere in a world space box already holding
/// `value`.
///
/// Both compute `value + (plane - value) * weight` and clamp the result to the
/// narrow band, where `plane` is the signed distance to the reference plane in
/// voxels and `weight` is somewhere in `0..=1`. So whenever `plane` sits at or
/// beyond a saturated `value` on the same side, the blend can only push further
/// out and the clamp puts it straight back. Clay's extra `min`/`max` against
/// `value` moves it the same way or not at all, so it does not weaken this.
///
/// That is a claim about a whole box rather than about one value, which is why
/// [`Alone`] cannot say it: the plane's distance varies across a brick, so the
/// brick's extent has to be in hand. `plane` is linear in position, so its
/// range over the box is its value at the centre give or take the box's half
/// extent projected onto the normal: there is no need to visit the eight
/// corners.
///
/// Conservative in the only direction that matters: a box grown by slack widens
/// that range and so makes the claim harder to satisfy, never easier.
fn blend_toward_plane_clamps_back(
    value: f32,
    box_min: Vec3,
    box_max: Vec3,
    plane_point: Vec3,
    plane_normal: Vec3,
    voxel_size: f32,
) -> bool {
    // In voxels, because that is the unit `apply` puts the plane distance in
    // and the unit the band's own bounds are expressed in.
    let middle = ((box_min + box_max) * 0.5 - plane_point).dot(plane_normal) / voxel_size;
    let spread = ((box_max - box_min) * 0.5).dot(plane_normal.abs()) / voxel_size;
    if value == INSIDE {
        middle + spread <= INSIDE
    } else if value == OUTSIDE {
        middle - spread >= OUTSIDE
    } else {
        // A constant part way through the band is a flat patch of real
        // surface, which is where these two are meant to be doing something.
        false
    }
}

/// The verdict's rules, one at a time, on a brick built by hand. What each
/// road asks of it (which ends it leaves alone, which plane) is held by
/// `skipping_tests.rs`, which strokes the classic brushes both ways, and by
/// `one_action_plans_each_stamp_as_the_classic_brush_does` in `compound.rs`.
#[cfg(test)]
mod tests {
    use glam::IVec3;
    use proptest::prelude::*;

    use super::*;
    use crate::brick::BrickCoord;
    use crate::mask::UNMASKED;

    /// The brick at the lattice's origin: voxels 0 to 31 on each axis, a
    /// world unit apart.
    fn brick(uniform: Option<f32>, mask: u8) -> BrickPreview {
        BrickPreview {
            coord: BrickCoord(IVec3::ZERO),
            lo: IVec3::ZERO,
            hi: IVec3::splat(31),
            uniform,
            mask: Some(mask),
        }
    }

    /// A stamp in the middle of [`brick`], reaching past every side of it,
    /// that leaves the inside alone.
    fn stamp() -> Stamped<'static> {
        let middle = Vec3::splat(15.5);
        Stamped {
            skipping: Skipping::On,
            voxel_size: 1.0,
            ends: [middle, middle],
            reach: 40.0,
            alone: Alone { inside: true, outside: false },
            plane: None,
            blur: None,
            layer: false,
        }
    }

    #[test]
    fn with_the_skipping_off_every_brick_is_whole() {
        let off = Stamped { skipping: Skipping::Off, ..stamp() };
        for uniform in [Some(INSIDE), Some(OUTSIDE), Some(0.0), None] {
            for mask in [UNMASKED, PROTECTED] {
                assert_eq!(off.of(&brick(uniform, mask)), BrickVerdict::Whole);
            }
        }
        assert_eq!(off.settled(), Settled::NONE);
    }

    #[test]
    fn a_brick_the_mask_protects_whole_is_left_out() {
        assert_eq!(stamp().of(&brick(None, PROTECTED)), BrickVerdict::Skip);
        assert_eq!(stamp().of(&brick(None, PROTECTED - 1)), BrickVerdict::Whole);
    }

    /// Out of reach of both ends of a step, and within reach of either.
    /// The far end is 40.5 from the brick's nearest face, past the reach
    /// of 40 even with a voxel of slack.
    #[test]
    fn a_brick_out_of_reach_of_both_ends_is_left_out() {
        let far = Vec3::new(-41.5, 15.5, 15.5);
        let away = Stamped { ends: [far, far], ..stamp() };
        assert_eq!(away.of(&brick(None, UNMASKED)), BrickVerdict::Skip);
        let line = Stamped { ends: [far, Vec3::splat(15.5)], ..stamp() };
        assert_eq!(line.of(&brick(None, UNMASKED)), BrickVerdict::Whole);
        let line = Stamped { ends: [Vec3::splat(15.5), far], ..stamp() };
        assert_eq!(line.of(&brick(None, UNMASKED)), BrickVerdict::Whole);
    }

    /// A layer is told of a brick what any brush is, and claims no voxel for
    /// what it holds: its bricks are not all the field it reads from. What it
    /// claims is the ball round its step.
    #[test]
    fn a_layer_leaves_out_bricks_and_claims_what_is_out_of_reach() {
        let layer = Stamped { layer: true, ..stamp() };
        for uniform in [Some(INSIDE), Some(OUTSIDE), None] {
            let brick = brick(uniform, UNMASKED);
            assert_eq!(layer.of(&brick), stamp().of(&brick));
        }
        let [one, other] = [Vec3::ZERO, Vec3::X * 8.0];
        let line = Stamped { ends: [one, other], ..layer };
        assert_eq!(line.settled(), Settled::NONE.inside_ball(Vec3::X * 4.0, layer.reach));
        assert_ne!(stamp().settled(), Settled::NONE);
    }

    #[test]
    fn a_brick_at_an_end_the_brush_leaves_alone_is_done_only_near_its_neighbours() {
        let near = BrickVerdict::OnlyNearDifferentNeighbours;
        assert_eq!(stamp().of(&brick(Some(INSIDE), UNMASKED)), near);
        assert_eq!(stamp().of(&brick(Some(OUTSIDE), UNMASKED)), BrickVerdict::Whole);
        assert_eq!(stamp().of(&brick(Some(0.0), UNMASKED)), BrickVerdict::Whole);
        let both = Stamped { alone: Alone { inside: true, outside: true }, ..stamp() };
        assert_eq!(both.of(&brick(Some(OUTSIDE), UNMASKED)), near);
        let neither = Stamped { alone: Alone::NEITHER, ..stamp() };
        assert_eq!(neither.of(&brick(Some(INSIDE), UNMASKED)), BrickVerdict::Whole);
        let settled = stamp().settled();
        assert!(settled.inside && !settled.outside);
        assert_eq!(settled.within, Some((Vec3::splat(15.5), 40.0)));
    }

    /// A plane under the brick's floor, facing up: the whole brick is
    /// beyond the band above it, so an empty brick is left out and a full
    /// one, which the plane would cut into, is not.
    #[test]
    fn an_empty_brick_wholly_above_the_plane_a_brush_levels_to_is_left_out() {
        let floor = Plane { point: Vec3::new(0.0, -10.0, 0.0), normal: Vec3::Y };
        let level = Stamped { alone: Alone::NEITHER, plane: Some(floor), ..stamp() };
        assert_eq!(level.of(&brick(Some(OUTSIDE), UNMASKED)), BrickVerdict::Skip);
        assert_eq!(level.of(&brick(Some(INSIDE), UNMASKED)), BrickVerdict::Whole);
        let through = Plane { point: Vec3::splat(15.5), normal: Vec3::Y };
        let level = Stamped { plane: Some(through), ..level };
        assert_eq!(level.of(&brick(Some(OUTSIDE), UNMASKED)), BrickVerdict::Whole);
    }

    proptest! {
        /// A brick left out for reach is out of reach of every voxel of it.
        #[test]
        fn a_brick_left_out_for_reach_is_out_of_reach_of_every_voxel_of_it(
            one in prop::array::uniform3(-80.0f32..110.0),
            other in prop::array::uniform3(-80.0f32..110.0),
            reach in 1.0f32..60.0,
            voxel in prop::array::uniform3(0i32..32),
        ) {
            let ends = [Vec3::from(one), Vec3::from(other)];
            let away = Stamped { ends, reach, alone: Alone::NEITHER, ..stamp() };
            if away.of(&brick(None, UNMASKED)) == BrickVerdict::Skip {
                let at = IVec3::from(voxel).as_vec3();
                prop_assert!(at.distance(ends[0]).min(at.distance(ends[1])) >= reach);
            }
        }
    }
}
