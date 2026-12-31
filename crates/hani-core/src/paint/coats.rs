// SPDX-License-Identifier: AGPL-3.0-only

//! The one-click coats: a base coat, a zenithal and a spongechop, each laid
//! on layers of its own. Stage 4 of `docs/PAINT-RACK.md`, section 7.
//!
//! Each adds its layers to the body's stack and fills them, voxel by voxel
//! of the narrow band, from what the field says of the surface there: which
//! way it faces, how much of a crease or an edge it is, and how high it
//! stands along the light. The mask holds each back as it holds a brush.
//! None records strokes: the application keeps which layers it added as one
//! undo entry ([`crate::undo::Change::LayersAdded`]).
//!
//! The light is a direction toward it, as the sun of a zenithal is: up is
//! +y, the front of the model +z.

use glam::{IVec3, Vec3};

use super::catch::{Foam, Frame};
#[cfg(test)]
use super::field::Rgba;
use super::layers::{Blend, LayerId};
use super::occlusion::crease_of;
use super::stroke::{Pigment, laid};
use crate::brush::facing::Slope;
use crate::mask::free;
use crate::progress::{Progress, Steps, Stretch};
use crate::surface::foot_of;
use crate::volume::Volume;
use crate::volume::plan::Visit;

/// The way toward a light `azimuth` degrees round from the front, toward
/// +x, and `height` degrees up from level.
pub fn light_from(azimuth: f32, height: f32) -> Vec3 {
    let (az, el) = (azimuth.to_radians(), height.to_radians());
    Vec3::new(el.cos() * az.sin(), el.sin(), el.cos() * az.cos()).normalize_or(Vec3::Y)
}

/// The zenithal's light as it starts: from above, a little to the front.
pub const ABOVE: (f32, f32) = (0.0, 75.0);

/// A zenithal: primers by how much each point faces a light.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zenithal {
    /// Toward the light.
    pub light: Vec3,
    pub dark: [u8; 3],
    /// Between the dark and the light, if there is a third primer.
    pub middle: Option<[u8; 3]>,
    pub bright: [u8; 3],
    /// How wide the spray's cone is, in degrees: narrow is a hard top
    /// light, wide a soft one.
    pub cone: f32,
    /// Whether the model shadows itself: a ray toward the light from each
    /// point, which costs time on a big model.
    pub shadows: bool,
}

impl Default for Zenithal {
    fn default() -> Self {
        Self {
            light: light_from(ABOVE.0, ABOVE.1),
            dark: [12, 12, 14],
            middle: None,
            bright: [245, 245, 240],
            cone: 60.0,
            shadows: false,
        }
    }
}

impl Zenithal {
    /// How lit a point is, 0..=1, from how squarely it faces the light,
    /// through the cone: a narrow cone leaves only what faces the light
    /// nearly head on lit.
    pub fn value(&self, facing: f32) -> f32 {
        let half = ((facing.clamp(-1.0, 1.0) + 1.0) * 0.5).clamp(0.0, 1.0);
        let sharpness = 90.0 / self.cone.clamp(5.0, 90.0);
        half.powf(sharpness)
    }

    /// The primer at a value.
    pub fn colour(&self, value: f32) -> [u8; 3] {
        let value = value.clamp(0.0, 1.0);
        match self.middle {
            None => mix(self.dark, self.bright, value),
            Some(middle) if value < 0.5 => mix(self.dark, middle, value * 2.0),
            Some(middle) => mix(middle, self.bright, value * 2.0 - 1.0),
        }
    }
}

/// A spongechop: a dark coat, a middle and a light sponged by how high,
/// how lit and how far out of a recess each point is, and a contrast over
/// them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spongechop {
    pub light: Vec3,
    pub dark: [u8; 3],
    pub middle: [u8; 3],
    pub bright: [u8; 3],
    /// A contrast paint laid over the three, if any.
    pub contrast: Option<[u8; 3]>,
    /// The sponge the middle and the light are dabbed with: how big one of
    /// its specks is, in millimetres, and its texture. How much it covers
    /// and what it prefers are the coat's own to say ([`Spongechop::weight`],
    /// [`Spongechop::shares`]).
    pub grain_mm: f32,
    pub foam: Foam,
    pub seed: u32,
}

impl Default for Spongechop {
    fn default() -> Self {
        Self {
            light: light_from(ABOVE.0, ABOVE.1),
            dark: [12, 12, 14],
            middle: [128, 128, 124],
            bright: [245, 245, 240],
            contrast: None,
            grain_mm: 0.5,
            foam: Foam::default(),
            seed: 1,
        }
    }
}

impl Spongechop {
    /// How much of the light a point earns, 0..=1: a mix of how much it
    /// faces the light, how high it stands along it, and how far it is out
    /// of a recess, of which a quarter of a full crease is all.
    pub fn weight(facing: f32, height: f32, crease: f32) -> f32 {
        let facing = (facing.clamp(-1.0, 1.0) + 1.0) * 0.5;
        let out_of_recess = (0.5 - 0.5 * crease.clamp(-1.0, 1.0) * 4.0).clamp(0.0, 1.0);
        (0.45 * facing + 0.3 * height.clamp(0.0, 1.0) + 0.25 * out_of_recess).clamp(0.0, 1.0)
    }

    /// The share of the surface the middle covers at a weight, and the
    /// light's: the light on less of it, and only the best of it.
    pub fn shares(weight: f32) -> (f32, f32) {
        (smooth(0.3, 0.6, weight), smooth(0.6, 0.85, weight))
    }
}

fn smooth(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(one: [u8; 3], other: [u8; 3], t: f32) -> [u8; 3] {
    std::array::from_fn(|channel| {
        (f32::from(one[channel]) * (1.0 - t) + f32::from(other[channel]) * t).round() as u8
    })
}

/// How many bricks a coat fills before it tells how far it is, and looks
/// whether it is to go on.
const BRICKS_AT_ONCE: usize = 64;

/// How much of a spongechop, in thousandths, is reading the shape. By
/// `examples/coat_costs.rs`.
const READING: u32 = 700;

impl Volume {
    /// Lay `pigment` over the whole of the active layer: its colour, or its
    /// finish on a Varnish layer. The mask holds it back.
    pub fn coat(&mut self, pigment: Pigment) {
        let Some((low, high)) = self.world_bounds() else {
            return;
        };
        let holds = self.layers().active_holds();
        let (lo, hi) = self.voxel_bounds(low, high);
        self.edit_paint(lo, hi, |_, _, held, protection| {
            laid(held, pigment, holds, free(protection))
        });
    }

    /// Fill the active layer, one of colour: `paint` says, for each voxel of
    /// the band, from where it is and how the field slopes there, what colour
    /// and how much of it. The mask holds it back. `None` if it was stopped,
    /// with some of it filled.
    fn fill_active(
        &mut self,
        telling: Stretch<'_>,
        paint: impl Fn(IVec3, Vec3, Slope<'_>) -> Option<([u8; 3], f32)> + Sync,
    ) -> Option<()> {
        let holds = self.layers().active_holds();
        let mut visits: Vec<Visit> = self
            .paintable_bricks()
            .map(|coord| Visit { coord, lo: coord.origin(), hi: coord.max_voxel(), state: () })
            .collect();
        let steps = Steps::new(telling, visits.len());
        for visits in visits.chunks_mut(BRICKS_AT_ONCE) {
            if !steps.goes_on() {
                return None;
            }
            self.edit_paint_by_slope(
                visits,
                |(), voxel, _, position, held, _, protection, slope| {
                    let Some((colour, amount)) = paint(voxel, position, slope) else {
                        return held;
                    };
                    let pigment = Pigment { colour, ..Pigment::PLAIN };
                    laid(held, pigment, holds, (amount * free(protection)).clamp(0.0, 1.0))
                },
            );
            steps.step(visits.len());
        }
        steps.goes_on().then_some(())
    }

    /// The whole of the active layer filled with `colour`.
    fn fill_whole(&mut self, telling: Stretch<'_>, colour: [u8; 3]) -> Option<()> {
        self.fill_active(telling, |_, _, _| Some((colour, 1.0)))
    }

    /// How far along `light` the body reaches, low and high, from its box.
    fn reach_along(&self, light: Vec3) -> (f32, f32) {
        let Some((low, high)) = self.world_bounds() else {
            return (0.0, 1.0);
        };
        let mut range = (f32::MAX, f32::MIN);
        for corner in 0..8 {
            let at = Vec3::new(
                if corner & 1 == 0 { low.x } else { high.x },
                if corner & 2 == 0 { low.y } else { high.y },
                if corner & 4 == 0 { low.z } else { high.z },
            );
            let along = at.dot(light);
            range = (range.0.min(along), range.1.max(along));
        }
        range
    }

    /// Whether something of the body stands between `from` and the light.
    fn shadowed(&self, from: Vec3, light: Vec3, length: f32) -> bool {
        let voxel_size = self.voxel_size();
        let mut travelled = voxel_size * 2.5;
        while travelled < length {
            let distance = self.sample_world(from + light * travelled);
            if distance < 0.0 {
                return true;
            }
            travelled += (distance * voxel_size).max(voxel_size);
        }
        false
    }

    /// A new layer, active, by this name and blend; `None` when the stack
    /// is full.
    fn coat_layer(&mut self, name: &str, blend: Blend) -> Option<LayerId> {
        self.add_layer(name, blend)
    }

    /// The whole body in one colour, on a new layer "Base coat" at the
    /// bottom of the stack. `false` when the stack is full.
    pub fn base_coat(&mut self, colour: [u8; 3]) -> bool {
        if self.coat_layer("Base coat", Blend::Normal).is_none() {
            return false;
        }
        let at = self.layers().active();
        self.reorder_layer(at, 0);
        self.fill_whole(Progress::default().whole(), colour).is_some()
    }

    /// A varnish over all of the body, on a new layer of the Varnish blend
    /// over the active one, "Varnish: Matte" and so on. `false` when the
    /// stack is full. Stage 6 of `docs/PAINT-RACK.md`.
    pub fn varnish_coat(&mut self, finish: crate::paint::Finish) -> bool {
        let name = format!("Varnish: {}", finish.label());
        if self.coat_layer(&name, Blend::Varnish).is_none() {
            return false;
        }
        self.coat(Pigment { finish, ..Pigment::PLAIN });
        true
    }

    /// A zenithal, on a new layer "Zenithal" over the active one. `false`
    /// when the stack is full.
    pub fn zenithal(&mut self, zenithal: &Zenithal) -> bool {
        if self.coat_layer("Zenithal", Blend::Normal).is_none() {
            return false;
        }
        let light = zenithal.light.normalize_or(Vec3::Y);
        let (low, high) = self.reach_along(light);
        let length = (high - low).max(self.voxel_size()) * 1.5;
        // The field while the paint is held: its bricks are shared, not
        // copied.
        let shape = zenithal.shadows.then(|| self.shape_only());
        self.fill_active(Progress::default().whole(), |_, position, slope| {
            let mut value = zenithal.value(slope.read().normalize_or_zero().dot(light));
            if value > 0.0 && shape.as_ref().is_some_and(|at| at.shadowed(position, light, length))
            {
                value *= 0.25;
            }
            Some((zenithal.colour(value), 1.0))
        })
        .is_some()
    }

    /// A spongechop: a layer each for the dark, the middle and the light,
    /// and one with the contrast blend for the contrast if there is one,
    /// over the active layer. `false` when the stack has no room for them.
    pub fn spongechop(&mut self, chop: &Spongechop) -> bool {
        self.spongechop_telling(chop, Progress::default().whole()).expect("nobody stopped it")
    }

    /// [`Volume::spongechop`], saying how far through it is in `telling` as
    /// it goes. It keeps out of a crease as a wash pools in one: by the ball
    /// rolled over the body ([`crate::paint::occlusion`]), whose relief is
    /// worked out here and now over all of it, which is seconds on a large
    /// body nobody has read. `None` if it was stopped, with some of its
    /// layers on the stack: for a copy, to be thrown away.
    pub fn spongechop_telling(&mut self, chop: &Spongechop, telling: Stretch<'_>) -> Option<bool> {
        let coats = 3 + usize::from(chop.contrast.is_some());
        if self.layers().len() + coats > super::layers::MAX_LAYERS {
            return Some(false);
        }
        let reading = READING as usize;
        let relief = self.relief_telling(telling.share(0..reading, 1000))?;
        let coat = |nth: usize| {
            let at = |nth: usize| reading + (1000 - reading) * nth / coats;
            telling.share(at(nth)..at(nth + 1), 1000)
        };
        let (reach, pooling) = (self.pooling_reach(), self.pooling());
        let light = chop.light.normalize_or(Vec3::Y);
        let (low, high) = self.reach_along(light);
        let span = (high - low).max(1e-3);
        let weight = |voxel: IVec3, position: Vec3, slope: Slope<'_>| {
            let foot = foot_of(voxel, slope.value(), slope.read());
            let crease = crease_of(relief.rolled_under(foot, reach), pooling);
            let facing = foot.map_or(0.0, |foot| foot.normal.dot(light));
            Spongechop::weight(facing, (position.dot(light) - low) / span, crease)
        };
        // A speck's world position is on the surface, as a sponge stamp's
        // is, so the middle and the light share the sponge's pattern.
        let speck = |position: Vec3, seed: u32| {
            Frame::speck(position, chop.grain_mm, chop.foam, chop.seed.wrapping_add(seed))
        };
        let dabbed = |share: f32, value: f32| ((share * 1.2 - value) / 0.2).clamp(0.0, 1.0);

        self.coat_layer("Spongechop: dark", Blend::Normal);
        self.fill_whole(coat(0), chop.dark)?;
        self.coat_layer("Spongechop: middle", Blend::Normal);
        self.fill_active(coat(1), |voxel, position, slope| {
            let (middle, _) = Spongechop::shares(weight(voxel, position, slope));
            let amount = dabbed(middle, speck(position, 0));
            (amount > 0.0).then_some((chop.middle, amount))
        })?;
        self.coat_layer("Spongechop: light", Blend::Normal);
        self.fill_active(coat(2), |voxel, position, slope| {
            let (_, bright) = Spongechop::shares(weight(voxel, position, slope));
            let amount = dabbed(bright, speck(position, 1));
            (amount > 0.0).then_some((chop.bright, amount))
        })?;
        if let Some(contrast) = chop.contrast {
            self.coat_layer("Spongechop: contrast", Blend::Contrast);
            self.fill_whole(coat(3), contrast)?;
        }
        Some(true)
    }
}

/// The paint of a layer at a voxel: what the tests read.
#[cfg(test)]
fn layer_at(volume: &Volume, layer: usize, voxel: IVec3) -> Rgba {
    volume.layer_fields()[layer].at(voxel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mask::PROTECTED;
    use crate::paint::field::BARE;
    use crate::paint::layers::LayerMeta;
    use proptest::prelude::*;

    fn ball() -> Volume {
        let mut volume = Volume::new(0.5);
        volume.seed_sphere(Vec3::ZERO, 10.0);
        volume
    }

    fn luma(rgb: Rgba) -> f32 {
        0.2126 * f32::from(rgb[0]) + 0.7152 * f32::from(rgb[1]) + 0.0722 * f32::from(rgb[2])
    }

    const TOP: IVec3 = IVec3::new(0, 20, 0);
    const BOTTOM: IVec3 = IVec3::new(0, -20, 0);

    /// A varnish coat is a Varnish layer whose finish is every voxel's,
    /// and lays no colour: what is seen is what was under it.
    #[test]
    fn a_varnish_coat_lays_a_finish_and_no_colour() {
        let mut volume = ball();
        volume.edit_paint(IVec3::splat(-30), IVec3::splat(30), |_, _, _, _| [200, 10, 10, 255]);
        let mut dirty = Vec::new();
        volume.take_dirty(&mut dirty);
        let seen = volume.display_paint().at(TOP);
        assert!(volume.varnish_coat(crate::paint::Finish::Gloss));
        volume.take_dirty(&mut dirty);
        assert_eq!(volume.layers().metas()[1].blend, Blend::Varnish);
        assert_eq!(
            volume.finish_at(TOP).to_bytes(),
            crate::paint::finish::FinishAmounts::pure(crate::paint::Finish::Gloss).to_bytes()
        );
        assert_eq!(volume.display_paint().at(TOP), seen, "a varnish changed the colour");
        // Hidden, it is no finish; flattened, it stays a varnish.
        let mut meta = volume.layers().metas()[1].clone();
        meta.visible = false;
        volume.set_layer_meta(1, meta.clone());
        assert!(volume.finish_at(TOP).is_none());
        volume.set_layer_meta(1, LayerMeta { visible: true, ..meta });
        volume.flatten_layers().expect("room");
        volume.take_dirty(&mut dirty);
        let blends: Vec<_> = volume.layers().metas().into_iter().map(|meta| meta.blend).collect();
        assert_eq!(blends, [Blend::Normal, Blend::Varnish], "a flatten lost the varnish");
        assert_eq!(
            volume.finish_at(TOP).to_bytes(),
            crate::paint::finish::FinishAmounts::pure(crate::paint::Finish::Gloss).to_bytes()
        );
        assert_eq!(volume.display_paint().at(TOP), seen);
    }

    /// A base coat goes at the bottom of the stack and covers the body.
    #[test]
    fn a_base_coat_covers_the_body_from_the_bottom() {
        let mut volume = ball();
        volume.add_layer("Over", Blend::Normal);
        assert!(volume.base_coat([200, 10, 10]));
        let names: Vec<_> = volume.layers().metas().into_iter().map(|meta| meta.name).collect();
        assert_eq!(names, ["Base coat", "Paint", "Over"]);
        assert_eq!(volume.layers().active(), 0);
        for voxel in [TOP, BOTTOM, IVec3::new(20, 0, 0)] {
            assert_eq!(layer_at(&volume, 0, voxel), [200, 10, 10, 255], "{voxel}");
        }
    }

    /// A zenithal from above is light on top and dark underneath, and a
    /// mask keeps it off.
    #[test]
    fn a_zenithal_is_light_on_top_and_dark_below() {
        let mut volume = ball();
        let (lo, hi) = (IVec3::splat(-30), IVec3::splat(30));
        volume.edit_mask(lo, hi, |_, at, _| if at.x < -15.0 / 2.0 { PROTECTED } else { 0 });
        let zenithal = Zenithal { light: Vec3::Y, ..Zenithal::default() };
        assert!(volume.zenithal(&zenithal));
        let layer = volume.layers().active();
        let (top, bottom) = (layer_at(&volume, layer, TOP), layer_at(&volume, layer, BOTTOM));
        assert!(luma(top) > 200.0 && luma(bottom) < 30.0, "{top:?} over {bottom:?}");
        assert_eq!(layer_at(&volume, layer, IVec3::new(-20, 0, 0)), BARE, "under the mask");
    }

    /// With shadows, a ball over a ball darkens the top of the lower one.
    #[test]
    fn a_zenithal_with_shadows_darkens_what_is_under_something() {
        let top_of_lower = IVec3::new(0, 12, 0);
        let lit = |shadows| {
            let mut volume = Volume::new(0.5);
            for centre in [Vec3::ZERO, Vec3::new(0.0, 16.0, 0.0)] {
                let mut one = Volume::new(0.5);
                one.seed_sphere(centre, 6.0);
                volume.begin_stroke();
                volume.union_from(&one);
                let _ = volume.end_stroke();
            }
            volume.zenithal(&Zenithal { light: Vec3::Y, shadows, ..Zenithal::default() });
            let layer = volume.layers().active();
            luma(layer_at(&volume, layer, top_of_lower))
        };
        assert!(lit(true) < lit(false) * 0.5, "{} against {}", lit(true), lit(false));
    }

    /// A spongechop makes its layers, dark everywhere, and the light more
    /// on top than underneath; with a contrast, a contrast layer over them.
    #[test]
    fn a_spongechop_is_dark_below_and_light_on_top() {
        let mut volume = ball();
        let chop =
            Spongechop { light: Vec3::Y, contrast: Some([150, 20, 20]), ..Spongechop::default() };
        assert!(volume.spongechop(&chop));
        let metas = volume.layers().metas();
        let names: Vec<_> = metas.iter().map(|meta| meta.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Paint",
                "Spongechop: dark",
                "Spongechop: middle",
                "Spongechop: light",
                "Spongechop: contrast"
            ]
        );
        assert_eq!(metas[4].blend, Blend::Contrast);
        // The light covers more of the top cap than of the bottom one.
        let covered = |layer: usize, upper: bool| {
            let mut count = 0;
            for x in -12..=12 {
                for z in -12..=12 {
                    for y in 14..=21 {
                        let voxel = IVec3::new(x, if upper { y } else { -y }, z);
                        if volume.sample_voxel(voxel).abs() < 0.5
                            && layer_at(&volume, layer, voxel)[3] > 0
                        {
                            count += 1;
                        }
                    }
                }
            }
            count
        };
        assert!(
            covered(3, true) > covered(3, false) * 3,
            "light on top {} and below {}",
            covered(3, true),
            covered(3, false)
        );
        assert_eq!(layer_at(&volume, 1, BOTTOM)[3], 255, "the dark does not cover");
    }

    /// A plate with a groove 1 mm wide and 2 deep down the middle of its top.
    fn grooved() -> Volume {
        let mut volume = Volume::new(0.25);
        let half = Vec3::new(8.0, 3.0, 6.0);
        let around = half + Vec3::splat(2.0);
        volume.edit_box(-around, around, |at, _| {
            let plate = (at.abs() - half).max_element();
            let groove = (at.x.abs() - 0.5).max(1.0 - at.y);
            (plate.max(-groove) / 0.25).clamp(crate::brick::INSIDE, crate::brick::OUTSIDE)
        });
        volume
    }

    /// The voxels nearest the surface that face up at `height`, millimetres,
    /// where `across` holds of how far they are from the middle of the groove.
    fn faces(volume: &Volume, height: f32, across: impl Fn(f32) -> bool) -> Vec<IVec3> {
        let y = (height / volume.voxel_size()).round() as i32;
        (-32..=32)
            .flat_map(|x| (-16..=16).map(move |z| IVec3::new(x, y, z)))
            .filter(|voxel| across(voxel.x.abs() as f32 * volume.voxel_size()))
            .filter(|voxel| volume.sample_voxel(*voxel).abs() < 0.5)
            .collect()
    }

    /// The light of a spongechop keeps out of what a wash pools in: the floor
    /// of a groove 1 mm wide and 2 deep. By the field's own bend at a voxel,
    /// which the coats went by until issue 449, the light covered 0.75 of that
    /// floor and 0.91 of the flat beside it, where a wash is 420 darker of 765
    /// in the groove (measured by this test). By the wash's own crease it
    /// covers none.
    #[test]
    fn the_light_of_a_spongechop_keeps_out_of_what_a_wash_pools_in() {
        let mean = |of: &[IVec3], read: &dyn Fn(IVec3) -> f32| {
            of.iter().map(|voxel| read(*voxel)).sum::<f32>() / of.len() as f32
        };
        let mut washed = grooved();
        let floor = faces(&washed, 1.0, |x| x < 0.3);
        let flat = faces(&washed, 3.0, |x| (3.0..6.0).contains(&x));
        assert!(floor.len() > 50 && flat.len() > 50, "{} and {}", floor.len(), flat.len());

        assert!(washed.base_coat([230; 3]));
        washed.add_layer("Wash", Blend::Wash).expect("room");
        washed.coat(Pigment { colour: [20, 15, 10], ..Pigment::PLAIN });
        washed.take_dirty(&mut Vec::new());
        let seen = |voxel| {
            washed.display_paint().at(voxel)[..3].iter().map(|c| f32::from(*c)).sum::<f32>()
        };
        let pooled = mean(&flat, &seen) - mean(&floor, &seen);
        assert!(pooled > 100.0, "the wash is only {pooled} darker in the groove");

        let mut chopped = grooved();
        assert!(chopped.spongechop(&Spongechop { light: Vec3::Y, ..Spongechop::default() }));
        let lit = |voxel| f32::from(layer_at(&chopped, 3, voxel)[3]) / 255.0;
        let (in_it, beside) = (mean(&floor, &lit), mean(&flat, &lit));
        assert!(beside > 0.9, "the light covers only {beside} of the flat");
        assert!(in_it < 0.5 * beside, "the light covers {in_it} of the groove's floor");

        // By the body's own pooling and reach, as the wash: with none, or with
        // a ball that rolls into the groove, its floor is no crease, and with a
        // greater one it is.
        let set: [(fn(&mut Volume), bool); 3] = [
            (|volume| volume.set_pooling(0.0), true),
            (|volume| volume.set_pooling_reach(0.25), true),
            (|volume| volume.set_pooling_reach(1.5), false),
        ];
        for (which, (set, is_lit)) in set.into_iter().enumerate() {
            let mut chopped = grooved();
            set(&mut chopped);
            assert!(chopped.spongechop(&Spongechop { light: Vec3::Y, ..Spongechop::default() }));
            let lit = |voxel| f32::from(layer_at(&chopped, 3, voxel)[3]) / 255.0;
            let in_it = mean(&floor, &lit);
            assert_eq!(in_it > 0.5, is_lit, "setting {which}: the light covers {in_it}");
        }
    }

    /// A second spongechop reads the relief the first one left on the body, and
    /// works none of it out again, though no layer of the body reads one.
    #[test]
    fn a_second_spongechop_reads_the_relief_of_the_first() {
        use crate::testing::tally::counted_here;
        let mut volume = Volume::new(0.25);
        volume.seed_sphere(Vec3::ZERO, 6.0);
        let mut coated = || {
            let mut copy = volume.to_coat_aside();
            let (laid, counts) = counted_here(|| copy.spongechop(&Spongechop::default()));
            assert!(laid);
            volume = copy;
            counts.rolled
        };
        assert!(coated() > 0);
        assert_eq!(coated(), 0);
    }

    /// A stop is heard while the shape is read and in each of the coats, and
    /// one that is not stopped is told to its end.
    #[test]
    fn a_stop_of_a_spongechop_is_heard_in_every_part() {
        let mut volume = Volume::new(0.25);
        volume.seed_sphere(Vec3::ZERO, 6.0);
        let chop = Spongechop { contrast: Some([150, 20, 20]), ..Spongechop::default() };
        for at in [1, 350, READING + 40, READING + 110, READING + 180, READING + 260] {
            let progress = Progress::that_stops_at(at);
            let mut copy = volume.to_write_aside();
            assert_eq!(copy.spongechop_telling(&chop, progress.whole()), None, "at {at}");
            let on = progress.thousandths();
            assert_eq!(on > READING, at > READING, "stopped at {at}, it went on to {on}");
        }
        let progress = Progress::default();
        assert_eq!(volume.spongechop_telling(&chop, progress.whole()), Some(true));
        assert_eq!(progress.thousandths(), 1000);
    }

    proptest! {
        /// A zenithal's value never falls as a point faces the light more,
        /// and a wider cone never leaves a point darker.
        #[test]
        fn more_facing_is_never_darker(
            a in -1.0f32..1.0,
            b in -1.0f32..1.0,
            narrow in 5.0f32..90.0,
            wider in 0.0f32..85.0,
        ) {
            let z = Zenithal { cone: narrow, ..Zenithal::default() };
            let wide = Zenithal { cone: (narrow + wider).min(90.0), ..Zenithal::default() };
            let (less, more) = (a.min(b), a.max(b));
            prop_assert!(z.value(more) >= z.value(less));
            prop_assert!(wide.value(a) >= z.value(a) - 1e-6);
        }

        /// A spongechop never puts more of the light in a recess than on
        /// the peak beside it, facing and height alike.
        #[test]
        fn a_recess_never_earns_more_light_than_a_peak(
            facing in -1.0f32..1.0,
            height in 0.0f32..1.0,
            recess in 0.0f32..1.0,
            peak in 0.0f32..1.0,
        ) {
            let in_recess = Spongechop::weight(facing, height, recess);
            let on_peak = Spongechop::weight(facing, height, -peak);
            prop_assert!(on_peak >= in_recess);
            let (m1, l1) = Spongechop::shares(in_recess);
            let (m2, l2) = Spongechop::shares(on_peak);
            prop_assert!(m2 >= m1 && l2 >= l1);
            prop_assert!(l1 <= m1 + 1e-6, "the light covers more than the middle");
        }
    }
}
