// SPDX-License-Identifier: AGPL-3.0-only

//! How much of a crease the surface is at a voxel: what a glaze, a wash or
//! a contrast pools by. And how shut in it is to the sky, the ambient
//! occlusion a textured export bakes.
//!
//! # The crease
//!
//! The rolling ball of `paint/ball.rs`, at the body's *Pooling reach*,
//! which is the ball's radius in millimetres: how deep the point lies under
//! the ball rolled over the surface, which is where a liquid lies thick,
//! and how far it stands out of the ball rolled round inside, which is where
//! it runs thin. Each depth is taken through `1 - e^(-pooling * depth / k)`,
//! so the crease rises at once from a flat and saturates late: a run of tone
//! from a ridge to a fold, and not the near on or off the rays gave. A fine
//! line deeper than the ball is wide goes as dark as a broad fold, by its
//! depth.
//!
//! Until 2026-11-28 the crease was this module's occlusion, six rays from
//! just off the surface reading only the field's sign, times `1.6 *
//! pooling` and clamped, and the field's one-voxel Laplacian for an edge.
//! One ray in six shut in was already most of a crease: it banded, it drew
//! dark blots where bumps met and nothing between, and it had no notion of
//! an edge broader than a voxel. The maintainer, of the paint pictures:
//! "The pooling / wash effect still doesn't work well. Maybe AO is not a
//! good proxy and we need something else?"
//!
//! # The occlusion
//!
//! Kept for what it is: from a point just off the surface, six rays across
//! the hemisphere it faces, each stepped out a few millimetres; a ray that
//! meets solid is shut in, the sooner the more. 0 open to the sky, 1 shut
//! in all round. A GLB's occlusion picture is baked from it
//! (`export/texture.rs`), which is ambient light and not paint.
//!
//! How strongly a body pools, and how large its ball is, are its own
//! settings ([`Volume::set_pooling`], [`Volume::set_pooling_reach`]), which
//! the application sets on every body from one number each in Paint's
//! LAYERS block, asked for by the maintainer on 2026-11-25 ("we just need a
//! AO intensity slider for the paint engine") and 2026-11-28 ("shrink/expand
//! the bleed of AO").

use contracts::debug_ensures;
use glam::{IVec3, Vec3};

use crate::paint::ball::{Relief, Rolled, relief_in_background};
use crate::volume::Volume;

/// How strongly a glaze, a wash or a contrast pools, unless it is told
/// otherwise: how fast the crease rises with the depth under the ball. At
/// 1, the first value of the setting, the maintainer found the pooling too
/// faint for a contrast paint to work ("The effect of AO needs to be
/// higher"), and at 1.5, the second, still too little on 2026-11-27.
pub const POOLING: f32 = 2.25;

/// How strongly it may be set to pool, from none to a third more than the
/// usual.
pub const POOLING_RANGE: std::ops::RangeInclusive<f32> = 0.0..=3.0;

/// The radius of the ball a glaze, a wash or a contrast pools under, in
/// millimetres, unless it is told otherwise. A millimetre: a fold up to two
/// millimetres wide on a figure is shut in, and a broader hollow is not
/// save at its foot.
///
/// The setting was a scale on the rays' steps until 2026-11-28, one by
/// default, from a quarter to four.
pub const POOLING_REACH: f32 = 1.0;

/// How large it may be set, in millimetres of radius.
pub const POOLING_REACH_RANGE: std::ops::RangeInclusive<f32> = 0.25..=4.0;

/// The depth under the ball, in millimetres, at which the usual pooling is
/// about nine tenths of a crease. The same for the height out of it on an
/// edge, at the [`EDGE_SHARE`] of it.
pub const POOL_DEPTH_MM: f32 = 0.5;

/// How much a crest as convex as the ball thins a film, against a recess
/// that thickens it wholly: a contrast's highlight is the undercoat showing,
/// which a crest shows less of than a fold is dark.
pub const EDGE_SHARE: f32 = 0.8;

/// The crease a point is, -1 a full edge to 1 shut in deep, from what the
/// ball found there and how strongly the paint pools.
///
/// Smooth in the depth, the convexity and the pooling, nought on a flat
/// whatever the pooling, nought everywhere at no pooling, and more depth,
/// more convexity or more pooling never less of a crease or an edge. A
/// film thins on what is convex at the ball's size, linearly in it: a
/// crest as round as the ball thins by its full share, one twice as broad
/// by half. (It thinned by how far a point stood out of the ball rolled
/// inside until round two of the rolling ball: a flat strip between two
/// fine lines stood out of it and read as a ridge.)
#[debug_ensures((-1.0..=1.0).contains(&ret), "from a full edge to a full crease")]
#[debug_requires(rolled.shut_mm >= 0.0 && (0.0..=1.0).contains(&rolled.convex), "a depth and a share")]
pub fn crease_of(rolled: Rolled, pooling: f32) -> f32 {
    let pooling = pooling.max(0.0);
    let into = 1.0 - (-pooling * rolled.shut_mm / POOL_DEPTH_MM).exp();
    let off = EDGE_SHARE * rolled.convex * (1.0 - (-pooling).exp());
    (into - off).clamp(-1.0, 1.0)
}

/// How far a ray is stepped, in millimetres, each step twice the last.
const FIRST_STEP_MM: f32 = 0.5;
const STEPS: usize = 4;

impl Volume {
    /// How shut in the surface is at `voxel`, 0 open to 1 shut in all
    /// round. See the module documentation. Not what paint pools by.
    pub fn occlusion_at(&self, voxel: IVec3) -> f32 {
        let sample = |at: IVec3| self.sample_voxel(at);
        let normal = Vec3::new(
            sample(voxel + IVec3::X) - sample(voxel - IVec3::X),
            sample(voxel + IVec3::Y) - sample(voxel - IVec3::Y),
            sample(voxel + IVec3::Z) - sample(voxel - IVec3::Z),
        )
        .normalize_or_zero();
        if normal == Vec3::ZERO {
            return 0.0;
        }
        // Just off the surface, whichever side of it the voxel is.
        let start = voxel.as_vec3() - normal * sample(voxel) + normal * 1.0;
        let (across, along) = normal.any_orthonormal_pair();
        let first = (FIRST_STEP_MM * self.pooling_reach / self.voxel_size()).max(1.0);
        let mut shut = 0.0;
        let rays = 6;
        for ray in 0..rays {
            let direction = if ray == 0 {
                normal
            } else {
                let turn = (ray - 1) as f32 * std::f32::consts::TAU / 5.0;
                (normal * 0.55 + (across * turn.cos() + along * turn.sin()) * 0.85).normalize()
            };
            let mut step = first;
            for at in 0..STEPS {
                let point = start + direction * step;
                if sample(point.round().as_ivec3()) < 0.0 {
                    // Shut in near is shut in more.
                    shut += 1.0 - at as f32 / STEPS as f32 * 0.6;
                    break;
                }
                step *= 2.0;
            }
        }
        (shut / rays as f32).clamp(0.0, 1.0)
    }

    /// What a ball of `radius_mm` finds at the point of the surface `voxel`
    /// answers for: one step down the field's gradient from it
    /// ([`crate::surface::foot`], as the stamps take it), as every voxel of
    /// the band through one point answers alike.
    pub fn rolled_at(&self, relief: &Relief, voxel: IVec3, radius_mm: f32) -> Rolled {
        relief.rolled_under(crate::surface::foot(|at| self.sample_voxel(at), voxel), radius_mm)
    }

    /// How much of a crease the surface is at `voxel`, -1 for a full edge
    /// to 1 deep under the ball: what a glaze, a wash and a contrast pool
    /// by. See the module documentation.
    #[cfg(test)]
    pub(crate) fn crease_at(&self, voxel: IVec3) -> f32 {
        let relief = self.relief(self.pooling_reach());
        self.crease_with(&relief, self.pooling_reach(), voxel)
    }

    /// How much of a crease the surface is at `voxel`, from the relief in hand
    /// and under a ball of `radius_mm` ([`Volume::film_ball`]), as a brick of
    /// the stack is put together.
    pub(crate) fn crease_with(&self, relief: &Relief, radius_mm: f32, voxel: IVec3) -> f32 {
        crease_of(self.rolled_at(relief, voxel, radius_mm), self.pooling())
    }

    /// How strongly a wash or a contrast pools on this body.
    pub fn pooling(&self) -> f32 {
        self.pooling
    }

    /// The radius of the ball a wash or a contrast pools under on this
    /// body, millimetres.
    pub fn pooling_reach(&self) -> f32 {
        self.pooling_reach
    }

    /// A ball this large, within [`POOLING_REACH_RANGE`]: every brick a
    /// pooling layer has paint in is put together again. At the next picture,
    /// or, where the relief is worked out in the background and films are
    /// drawn already, some at each [`Volume::pump_relief`] once it is read by
    /// the new ball, and each is drawn as it was until then.
    pub fn set_pooling_reach(&mut self, reach: f32) {
        let reach = if reach.is_nan() { POOLING_REACH } else { reach };
        let reach = reach.clamp(*POOLING_REACH_RANGE.start(), *POOLING_REACH_RANGE.end());
        if reach == self.pooling_reach {
            return;
        }
        let was = std::mem::replace(&mut self.pooling_reach, reach);
        if !self.layers_read_the_shape() {
            return;
        }
        // A film that was put together left a relief behind, be it empty.
        if relief_in_background() && self.relief_cache().is_held() {
            self.pool_by_another_ball(was);
        } else {
            self.relief_cache().pool_by_the_setting();
            self.restack();
        }
    }

    /// Pool a wash or a contrast this strongly, within [`POOLING_RANGE`]:
    /// every brick a pooling layer has paint in is put together again, when
    /// [`Volume::set_pooling_reach`] says.
    pub fn set_pooling(&mut self, pooling: f32) {
        let pooling = pooling.clamp(*POOLING_RANGE.start(), *POOLING_RANGE.end());
        if pooling == self.pooling {
            return;
        }
        self.pooling = pooling;
        if !self.layers_read_the_shape() {
            return;
        }
        if relief_in_background() {
            self.films_wait_their_turn();
        } else {
            self.restack();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// Two balls side by side: where they meet is shut in, and the far side
    /// of either is open.
    fn two_balls() -> Volume {
        let mut volume = Volume::new(0.25);
        for centre in [Vec3::new(-3.6, 0.0, 0.0), Vec3::new(3.6, 0.0, 0.0)] {
            let mut one = Volume::new(0.25);
            one.seed_sphere(centre, 4.0);
            volume.begin_stroke();
            volume.union_from(&one);
            let _ = volume.end_stroke();
        }
        volume
    }

    /// The voxel of the surface reached from `from` walking along `way`.
    fn on_surface(volume: &Volume, from: Vec3, way: Vec3) -> IVec3 {
        let mut at = from;
        while volume.sample_world(at) < 0.0 {
            at += way * 0.05;
        }
        (at / volume.voxel_size()).round().as_ivec3()
    }

    /// The AO's reach: at the bottom of a trench 8 mm wide and 5 mm deep, a
    /// short reach finds open sky and a long one finds the walls; and the
    /// setting is held to its range.
    #[test]
    fn a_longer_reach_finds_a_wider_recess() {
        let mut volume = Volume::new(0.25);
        let reach = Vec3::splat(14.0);
        volume.edit_box(-reach, reach, |position, _| {
            let slab = position.y;
            let trench = (position.x.abs() - 4.0).max(-5.0 - position.y);
            (slab.max(-trench) / 0.25).clamp(crate::brick::INSIDE, crate::brick::OUTSIDE)
        });
        let bottom = (Vec3::new(0.0, -5.0, 0.0) / 0.25).round().as_ivec3();
        volume.set_pooling_reach(0.25);
        let near = volume.occlusion_at(bottom);
        volume.set_pooling_reach(4.0);
        let far = volume.occlusion_at(bottom);
        assert!(near < 0.1, "a reach of a quarter saw the walls: {near}");
        assert!(far > near + 0.3, "a reach of four saw no more: {near} then {far}");

        volume.set_pooling_reach(100.0);
        assert_eq!(volume.pooling_reach(), *POOLING_REACH_RANGE.end());
        volume.set_pooling_reach(f32::NAN);
        assert_eq!(volume.pooling_reach(), POOLING_REACH);
    }

    /// The ball's reach: in a trench 2 mm wide and 2 deep, a ball of a
    /// quarter of a millimetre lies on the floor and the crease there is
    /// slight; one of two millimetres is held off it and the floor is deep
    /// in a crease.
    #[test]
    fn a_larger_ball_pools_a_wider_trench() {
        let mut volume = Volume::new(0.25);
        let reach = Vec3::new(8.0, 6.0, 3.0);
        volume.edit_box(-reach, reach, |position, _| {
            let slab = position.y;
            let trench = (position.x.abs() - 1.0).max(-2.0 - position.y);
            (slab.max(-trench) / 0.25).clamp(crate::brick::INSIDE, crate::brick::OUTSIDE)
        });
        let floor = on_surface(&volume, Vec3::new(0.0, -2.5, 0.0), Vec3::Y);
        volume.set_pooling_reach(0.25);
        let small = volume.crease_at(floor);
        volume.set_pooling_reach(2.0);
        let large = volume.crease_at(floor);
        assert!(small < 0.3, "a quarter millimetre ball pooled {small} on the floor");
        assert!(large > 0.8, "a two millimetre ball pooled only {large} on the floor");
    }

    /// The surface near where two balls meet is far more shut in than the
    /// top of either, which is open to the sky, and more of a crease.
    #[test]
    fn where_two_balls_meet_is_shut_in() {
        let volume = two_balls();
        let neck = on_surface(&volume, Vec3::new(0.0, 0.0, 0.0), Vec3::Y);
        let top = on_surface(&volume, Vec3::new(3.6, 0.0, 0.0), Vec3::Y);
        let (shut, open) = (volume.occlusion_at(neck), volume.occlusion_at(top));
        assert!(shut > 0.3, "the neck is only {shut} shut in");
        assert!(open < 0.1, "the top of a ball is {open} shut in");
        assert!(volume.crease_at(neck) > 0.5, "the neck is {} of a crease", volume.crease_at(neck));
        // The top is no crease: it thins by how convex it is, a dome four
        // times the ball's radius reading about a half.
        let top = volume.crease_at(top);
        assert!((-0.4..0.0).contains(&top), "the top is {top}");
    }

    /// A dark wash over a light coat is seen darker where the two balls
    /// meet than on top of either: it pools by the crease.
    #[test]
    fn a_wash_pools_where_the_balls_meet() {
        use crate::paint::layers::Blend;
        let mut volume = two_balls();
        let (lo, hi) = (IVec3::splat(-60), IVec3::splat(60));
        volume.edit_paint(lo, hi, |_, _, _, _| [230, 230, 230, 255]);
        volume.add_layer("Wash", Blend::Wash).expect("room");
        volume.edit_paint(lo, hi, |_, _, _, _| [20, 15, 10, 255]);
        let mut dirty = Vec::new();
        volume.take_dirty(&mut dirty);
        let lightness = |voxel: IVec3| {
            let [r, g, b, _] = volume.display_paint().at(voxel);
            u32::from(r) + u32::from(g) + u32::from(b)
        };
        let neck = lightness(on_surface(&volume, Vec3::ZERO, Vec3::Y));
        let top = lightness(on_surface(&volume, Vec3::new(3.6, 0.0, 0.0), Vec3::Y));
        assert!(neck + 120 < top, "the wash is {neck} at the neck and {top} on top");
    }

    /// The more a body pools, the darker a wash is along a line from the
    /// neck out to the top of a ball. Setting it puts the stack together
    /// again.
    #[test]
    fn pooling_more_darkens_the_recess_more() {
        use crate::paint::layers::Blend;
        let mut volume = two_balls();
        let (lo, hi) = (IVec3::splat(-60), IVec3::splat(60));
        volume.edit_paint(lo, hi, |_, _, _, _| [230, 230, 230, 255]);
        volume.add_layer("Wash", Blend::Wash).expect("room");
        volume.edit_paint(lo, hi, |_, _, _, _| [60, 40, 20, 255]);
        let line: Vec<IVec3> = (0..=18)
            .map(|step| on_surface(&volume, Vec3::new(step as f32 * 0.2, 0.0, 0.0), Vec3::Y))
            .collect();
        let top = *line.last().expect("a line");
        let mut darker = Vec::new();
        for pooling in [0.0, 1.0, POOLING, 3.0] {
            volume.set_pooling(pooling);
            let mut dirty = Vec::new();
            volume.take_dirty(&mut dirty);
            let lightness = |voxel: IVec3| {
                let [r, g, b, _] = volume.display_paint().at(voxel);
                i32::from(r) + i32::from(g) + i32::from(b)
            };
            darker.push(line.iter().map(|voxel| lightness(top) - lightness(*voxel)).sum::<i32>());
        }
        assert!(
            darker.windows(2).all(|pair| pair[1] > pair[0]),
            "the wash is not darker along the line with more pooling: {darker:?}"
        );
        assert_eq!(volume.pooling(), 3.0);
        volume.set_pooling(9.0);
        assert_eq!(volume.pooling(), *POOLING_RANGE.end());
    }

    /// A copy pools as its source does, one moved by whole bricks or by less
    /// too, so what is saved from one, or put together in one before the
    /// setting is given to it, is the same film.
    #[test]
    fn a_copy_pools_as_its_source_does() {
        let mut volume = Volume::new(1.0);
        volume.set_pooling(3.0);
        volume.set_pooling_reach(*POOLING_REACH_RANGE.end());
        for offset in [IVec3::ZERO, IVec3::new(5, -3, 9)] {
            let copy = volume.shifted(offset);
            assert_eq!(copy.pooling(), 3.0, "moved by {offset}");
            assert_eq!(copy.pooling_reach(), *POOLING_REACH_RANGE.end(), "moved by {offset}");
        }
    }

    /// A single ball is open everywhere and is no crease: a film thins on it
    /// evenly, by how convex it is.
    #[test]
    fn a_ball_is_open_all_round() {
        let mut volume = Volume::new(0.25);
        volume.seed_sphere(Vec3::ZERO, 4.0);
        for voxel in [IVec3::new(16, 0, 0), IVec3::new(0, -16, 0), IVec3::new(0, 0, 16)] {
            assert!(volume.occlusion_at(voxel) < 0.1, "{voxel}");
            let crease = volume.crease_at(voxel);
            assert!((-0.4..0.0).contains(&crease), "{voxel}: {crease}");
        }
    }

    proptest! {
        /// The crease is a smooth run of tone: nought on a flat and at no
        /// pooling, more depth or more pooling is more of a crease (or an
        /// edge), and a small change of depth is a small change of crease.
        #[test]
        fn the_crease_rises_with_depth_and_pooling_and_is_smooth(
            shut in 0.0f32..3.0,
            convex in 0.0f32..1.0,
            more in 0.0f32..1.0,
            pooling in 0.0f32..3.0,
        ) {
            prop_assert_eq!(crease_of(Rolled::default(), pooling), 0.0);
            prop_assert_eq!(crease_of(Rolled { shut_mm: shut, convex, ..Rolled::default() }, 0.0), 0.0);
            let at = |shut_mm: f32, convex: f32, pooling: f32| {
                crease_of(Rolled { shut_mm, convex: convex.min(1.0), ..Rolled::default() }, pooling)
            };
            prop_assert!(at(shut + more, convex, pooling) >= at(shut, convex, pooling));
            prop_assert!(at(shut, convex + more, pooling) <= at(shut, convex, pooling));
            let into = at(shut, 0.0, pooling);
            prop_assert!(at(shut, 0.0, pooling + more) >= into);
            // A hundredth of a millimetre moves it by no more than the
            // steepest the transfer is, at its foot: pooling over the pool
            // depth, six hundredths at the top of the range.
            let steepest = 0.01 * pooling / POOL_DEPTH_MM + 1e-4;
            prop_assert!((at(shut + 0.01, convex, pooling) - at(shut, convex, pooling)).abs() <= steepest);
        }
    }
}
