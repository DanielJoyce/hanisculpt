// SPDX-License-Identifier: AGPL-3.0-only

//! The finish of a surface as amounts that blend: how much of it is metal,
//! how much of that metal is a metallic paint's flakes, how much of it is
//! under a varnish's clear coat, and how rough that coat is.
//!
//! # Why amounts, and not a code
//!
//! Until 2026-11-28 a voxel's finish was one code (matte, satin, gloss,
//! metallic, chrome or none), decided from the top of the stack down by
//! the first shown layer with half a coat or more there, and handed to the
//! mesh by the nearest voxel and to the shader as a flat integer. Two
//! faults followed, both found by the maintainer on 2026-11-28: "when
//! laying transparent glazes or contrast over a metal it loses its
//! sparkle. Also where different kinds of paint overlap and feather into
//! each other there is a jagged edge."
//!
//! * A glaze, a wash or a contrast is a film that is seen through
//!   ([`super::layers`], `Film`), and the colour under it was composited
//!   as one; but for the finish ANY layer but a varnish or a metal with
//!   half a coat gave "none", so a contrast over a metallic took the metal
//!   away wherever it had half a coat.
//! * The colour of a vertex is blended over its cell's eight voxels
//!   ([`super::field::PaintField::rgba_weighted_at_cells`]), and so is
//!   smooth across a soft edge. The finish switched from one code to the
//!   next where the coverage passed half a coat, voxel by voxel, along a
//!   staircase of whole triangles.
//!
//! # What is put together
//!
//! [`FinishAmounts`], four numbers 0..=1, laid up the stack bottom to top
//! by each layer's coverage times its opacity, `k`, as the colour is:
//!
//! | Layer | Metal and flake | Clear coat |
//! |---|---|---|
//! | Normal, not metal | covered: toward none by `k` | covered by `k` |
//! | Metal (any blend but Varnish) | toward a full metal by `k`, its flakes toward one (a metallic) or none (chrome) | covered by `k` |
//! | Glaze, Wash, Contrast | let through, less the share the film hides, `k * hidden` | the same |
//! | Multiply, Screen | let through whole | let through whole |
//! | Varnish | let through whole | toward a full coat of its own roughness by `k` |
//!
//! A varnish is clear: under it a metal is still metal, its reflection as
//! rough as the coat (a matte varnish dulls a metallic, as it does on a
//! model). A varnish laid with a metal's code (no tool lays one, but a
//! file could hold one) is a metal layer of that metal.
//!
//! The flake amount is a share of the whole surface, never more than the
//! metal: a metal half flakes and half not is between a metallic paint's
//! roughness and chrome's ([`FinishAmounts::metal_roughness`]), which is
//! what chrome feathered into a metallic is.

use contracts::debug_ensures;
use glam::{IVec3, Vec3};

use super::Finish;
use super::field::{PaintField, Rgba};
use super::layers::{Blend, LayerMeta};
use crate::brick::BrickCoord;
use crate::volume::corners::{CORNERS, corner_weights, corners_at_cells};

/// The finish at a point, as amounts that blend. See the module's notes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FinishAmounts {
    /// How much of the surface is metal, 0..=1.
    pub metal: f32,
    /// How much of it is a metallic paint's flakes, 0..=`metal`: the rest
    /// of the metal is chrome.
    pub flake: f32,
    /// How much of it is under a varnish's clear coat, 0..=1.
    pub coat: f32,
    /// How rough that clear coat is, 0..=1. Means nothing where `coat` is
    /// nought, and is nought there.
    pub coat_roughness: f32,
}

impl FinishAmounts {
    /// No finish: the paint's or the material's own.
    pub const NONE: FinishAmounts =
        FinishAmounts { metal: 0.0, flake: 0.0, coat: 0.0, coat_roughness: 0.0 };

    /// A whole coat of one finish.
    pub fn pure(finish: Finish) -> Self {
        match finish {
            Finish::Metallic => FinishAmounts { metal: 1.0, flake: 1.0, ..Self::NONE },
            Finish::Chrome => FinishAmounts { metal: 1.0, ..Self::NONE },
            Finish::Matte | Finish::Satin | Finish::Gloss => FinishAmounts {
                coat: 1.0,
                coat_roughness: finish.roughness_and_metal().0,
                ..Self::NONE
            },
        }
    }

    /// Whether there is no finish here at all.
    pub fn is_none(self) -> bool {
        self.metal <= 0.0 && self.coat <= 0.0
    }

    /// As the finish field stores it and a vertex carries it: metal, flake,
    /// coat and the coat's roughness, a byte each. No finish is four
    /// noughts.
    #[debug_ensures(ret[1] <= ret[0], "no more flake than metal")]
    #[debug_ensures(ret[2] != 0 || ret[3] == 0, "no roughness without a coat")]
    pub fn to_bytes(self) -> Rgba {
        // Rounded by adding a half and truncating, which for a value that
        // is not negative is the same and is not a call into the maths
        // library: this is done for every painted voxel of a brick each
        // time the stack is put together.
        let byte = |amount: f32| (amount.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let metal = byte(self.metal);
        let coat = byte(self.coat);
        [
            metal,
            byte(self.flake).min(metal),
            coat,
            if coat == 0 { 0 } else { byte(self.coat_roughness) },
        ]
    }

    pub fn from_bytes([metal, flake, coat, roughness]: Rgba) -> Self {
        let amount = |byte: u8| f32::from(byte) / 255.0;
        FinishAmounts {
            metal: amount(metal),
            flake: amount(flake.min(metal)),
            coat: amount(coat),
            coat_roughness: if coat == 0 { 0.0 } else { amount(roughness) },
        }
    }

    /// How rough the metal here is, by how much of it is flakes: a
    /// metallic paint's roughness where all of it is, chrome's where none
    /// is, and in between where a metallic and chrome meet.
    pub fn metal_roughness(self) -> f32 {
        let metallic = Finish::Metallic.roughness_and_metal().0;
        let chrome = Finish::Chrome.roughness_and_metal().0;
        let share = if self.metal > 0.0 { (self.flake / self.metal).clamp(0.0, 1.0) } else { 1.0 };
        chrome + (metallic - chrome) * share
    }

    /// How rough and how metal the surface is, each 0..=1, where what is
    /// under the finish is `base` rough: what an export's roughness and
    /// metal picture holds. The shader mixes its surface by the same rule
    /// (`sculpt.wgsl`, and `hani_gpu::lights::Surface::finished`): the coat
    /// first, over what is not metal and over the metal's reflection, then
    /// the metal over that by its share. A whole coat of one finish is
    /// [`Finish::roughness_and_metal`].
    #[debug_ensures((0.0..=1.0).contains(&ret.0) && (0.0..=1.0).contains(&ret.1))]
    pub fn roughness_and_metal(self, base: f32) -> (f32, f32) {
        let coat = self.coat.clamp(0.0, 1.0);
        let metal = self.metal.clamp(0.0, 1.0);
        let coated = |rough: f32| rough + (self.coat_roughness - rough) * coat;
        let under = coated(base);
        let shine = coated(self.metal_roughness());
        ((under + (shine - under) * metal).clamp(0.0, 1.0), metal)
    }

    /// This finish with a layer laid over it, `k` its coverage times its
    /// opacity, 0..=1. See the module's table.
    #[debug_ensures(ret.flake <= ret.metal + 1e-5, "no more flake than metal")]
    #[debug_ensures([ret.metal, ret.flake, ret.coat, ret.coat_roughness]
        .iter()
        .all(|amount| (0.0..=1.0 + 1e-5).contains(amount)))]
    pub(crate) fn laid(self, how: Laid, k: f32) -> Self {
        let k = k.clamp(0.0, 1.0);
        let kept = |share: f32| FinishAmounts {
            metal: self.metal * share,
            flake: self.flake * share,
            coat: self.coat * share,
            coat_roughness: if self.coat * share > 0.0 { self.coat_roughness } else { 0.0 },
        };
        match how {
            Laid::Covers => kept(1.0 - k),
            Laid::Through => self,
            Laid::Film { hidden } => kept(1.0 - k * hidden.clamp(0.0, 1.0)),
            Laid::Metal { flakes } => {
                let under = kept(1.0 - k);
                FinishAmounts {
                    metal: under.metal + k,
                    flake: under.flake + if flakes { k } else { 0.0 },
                    ..under
                }
            }
            Laid::Clear { roughness } => {
                let coat = self.coat + k * (1.0 - self.coat);
                let coat_roughness = if coat > 0.0 {
                    (self.coat_roughness * self.coat * (1.0 - k) + roughness * k) / coat
                } else {
                    0.0
                };
                FinishAmounts { coat, coat_roughness: coat_roughness.clamp(0.0, 1.0), ..self }
            }
        }
    }
}

/// How a layer's paint lies on the finish under it. See the module's table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Laid {
    /// Hides it, as a coat of paint does.
    Covers,
    /// Leaves it as it was.
    Through,
    /// Lets it through, less the share `hidden` of a full coat that a
    /// film hides.
    Film { hidden: f32 },
    /// A metal: a metallic paint's, `flakes`, or chrome.
    Metal { flakes: bool },
    /// A varnish's clear coat, this rough.
    Clear { roughness: f32 },
}

impl Laid {
    /// How a layer's paint lies on the finish, its paint there `rgba` and
    /// the surface `crease` (-1 an edge to 1 shut in).
    pub(crate) fn of(meta: &LayerMeta, rgba: Rgba, crease: f32) -> Self {
        if meta.blend == Blend::Varnish {
            return match Finish::held(rgba) {
                Some(finish) if finish.is_metal() => {
                    Laid::Metal { flakes: finish == Finish::Metallic }
                }
                Some(finish) => Laid::Clear { roughness: finish.roughness_and_metal().0 },
                None => Laid::Through,
            };
        }
        if meta.metal {
            return Laid::Metal { flakes: !meta.chrome };
        }
        match meta.blend {
            Blend::Normal => Laid::Covers,
            Blend::Multiply | Blend::Screen => Laid::Through,
            Blend::Glaze | Blend::Wash | Blend::Contrast | Blend::Varnish => {
                Laid::Film { hidden: meta.blend.hides(crease) }
            }
        }
    }
}

/// One voxel's finish put together, from its layers bottom to top with
/// what each holds there, and how concave the surface is there: what the
/// finish field stores, as [`FinishAmounts::to_bytes`].
pub(crate) fn finish_voxel<'a>(
    layers: impl Iterator<Item = (&'a LayerMeta, Rgba)>,
    crease: f32,
) -> Rgba {
    let mut finish = FinishAmounts::NONE;
    for (meta, rgba) in layers {
        // Nothing but a varnish or a metal makes a finish out of none.
        if rgba[3] == 0 || (finish.is_none() && meta.blend != Blend::Varnish && !meta.metal) {
            continue;
        }
        let k = f32::from(rgba[3]) / 255.0 * meta.opacity.clamp(0.0, 1.0);
        if k <= 0.0 {
            continue;
        }
        finish = finish.laid(Laid::of(meta, rgba, crease), k);
    }
    finish.to_bytes()
}

/// The finish at each of `cells`, blended from the eight voxels at the
/// corners of the cell by where the vertex is in it, `within`, as the
/// colour is ([`PaintField::rgba_weighted_at_cells`]): what a vertex there
/// is drawn with. The metal, the flake and the coat are amounts and are
/// blended as they are; the coat's roughness by how much coat each corner
/// has.
#[contracts::debug_ensures(out.len() == old(out.len()) + cells.len(), "one finish for each cell")]
pub(crate) fn finish_weighted_at_cells(
    field: &PaintField,
    coord: BrickCoord,
    cells: &[IVec3],
    within: &[Vec3],
    out: &mut Vec<Rgba>,
) {
    debug_assert_eq!(cells.len(), within.len(), "a place in its cell for each cell");
    let mut at = within.iter();
    corners_at_cells(field.bricks(), coord, cells, |corners| {
        out.push(blended(corners, at.next().copied().unwrap_or(Vec3::splat(0.5))));
    });
}

/// A mesh with no finish at any vertex holds none, as one of a body with none
/// does, so that the two are the same mesh (`handed_on.rs`).
pub(crate) fn none_if_bare(finish: &mut Vec<Rgba>) {
    if finish.iter().all(|vertex| *vertex == super::field::BARE) {
        finish.clear();
    }
}

/// The finish `within` a cell, from the eight voxels at its corners: see
/// [`finish_weighted_at_cells`]. In bytes, not through [`FinishAmounts`]:
/// this is every vertex of a finished body at every remesh.
#[inline]
pub(crate) fn blended(corners: [Rgba; 8], within: Vec3) -> Rgba {
    let (mut metal, mut flake, mut coat, mut rough) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for ([m, f, c, r], weight) in corners.into_iter().zip(corner_weights(within)) {
        let c = f32::from(c) * weight;
        metal += f32::from(m) * weight;
        flake += f32::from(f.min(m)) * weight;
        coat += c;
        rough += f32::from(r) * c;
    }
    let byte = |value: f32| (value.clamp(0.0, 255.0) + 0.5) as u8;
    let rough = if coat > 0.0 { byte(rough / coat) } else { 0 };
    let (metal, coat) = (byte(metal), byte(coat));
    [metal, byte(flake).min(metal), coat, if coat == 0 { 0 } else { rough }]
}

/// The finish at a point between voxels, `at` in voxels, blended from the
/// eight voxels round it as [`finish_weighted_at_cells`] blends a cell's:
/// what an export's roughness and metal picture is baked from.
pub(crate) fn finish_sampled(field: &PaintField, at: Vec3) -> FinishAmounts {
    if field.is_empty() {
        return FinishAmounts::NONE;
    }
    let low = at.floor();
    let weights = corner_weights(at - low);
    let low = low.as_ivec3();
    let mut out = FinishAmounts::NONE;
    let mut rough = 0.0;
    for (step, weight) in CORNERS.into_iter().zip(weights) {
        if weight <= 0.0 {
            continue;
        }
        let here = FinishAmounts::from_bytes(field.at(low + step));
        out.metal += here.metal * weight;
        out.flake += here.flake * weight;
        out.coat += here.coat * weight;
        rough += here.coat_roughness * here.coat * weight;
    }
    out.coat_roughness = if out.coat > 0.0 { (rough / out.coat).clamp(0.0, 1.0) } else { 0.0 };
    out.flake = out.flake.min(out.metal);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn meta(blend: Blend, metal: bool, chrome: bool) -> LayerMeta {
        LayerMeta { blend, metal, chrome, ..LayerMeta::plain(1, "test") }
    }

    fn amounts() -> impl Strategy<Value = FinishAmounts> {
        (0.0f32..=1.0, 0.0f32..=1.0, 0.0f32..=1.0, 0.0f32..=1.0).prop_map(
            |(metal, flaky, coat, coat_roughness)| FinishAmounts {
                metal,
                flake: metal * flaky,
                coat,
                coat_roughness: if coat > 0.0 { coat_roughness } else { 0.0 },
            },
        )
    }

    fn laid() -> impl Strategy<Value = Laid> {
        prop_oneof![
            Just(Laid::Covers),
            Just(Laid::Through),
            (0.0f32..=1.0).prop_map(|hidden| Laid::Film { hidden }),
            any::<bool>().prop_map(|flakes| Laid::Metal { flakes }),
            (0.0f32..=1.0).prop_map(|roughness| Laid::Clear { roughness }),
        ]
    }

    /// How far apart two finishes are: the most any amount differs by.
    fn apart(a: FinishAmounts, b: FinishAmounts) -> f32 {
        [a.metal - b.metal, a.flake - b.flake, a.coat - b.coat, a.coat_roughness - b.coat_roughness]
            .into_iter()
            .map(f32::abs)
            .fold(0.0, f32::max)
    }

    /// A whole coat of each finish over nothing is that finish, and reads
    /// back through its bytes as the roughness and metal it always had.
    #[test]
    fn a_whole_coat_is_its_finish() {
        for finish in Finish::ALL {
            let laid =
                Laid::of(&meta(Blend::Varnish, false, false), [finish.code(), 0, 0, 255], 0.0);
            let amounts = FinishAmounts::NONE.laid(laid, 1.0);
            assert_eq!(amounts, FinishAmounts::pure(finish), "{finish}");
            let back = FinishAmounts::from_bytes(amounts.to_bytes());
            let (rough, metal) = back.roughness_and_metal(Finish::Matte.roughness_and_metal().0);
            let (want_rough, want_metal) = finish.roughness_and_metal();
            assert!((rough - want_rough).abs() < 0.5 / 255.0 + 1e-6, "{finish}: {rough}");
            assert_eq!(metal, want_metal, "{finish}");
        }
        assert_eq!(FinishAmounts::NONE.to_bytes(), [0; 4]);
    }

    /// A contrast over a metallic on a flat, the worked case the maintainer
    /// found: a full coat hides an eighth of what is under it, so seven
    /// eighths of the metal and of its flakes stay.
    #[test]
    fn a_contrast_over_a_metallic_keeps_most_of_its_metal() {
        let gold = meta(Blend::Normal, true, false);
        let contrast = meta(Blend::Contrast, false, false);
        let bytes = finish_voxel(
            [(&gold, [200, 160, 40, 255]), (&contrast, [40, 90, 150, 255])].into_iter(),
            0.0,
        );
        let finish = FinishAmounts::from_bytes(bytes);
        let hidden = Blend::Contrast.hides(0.0);
        assert!((hidden - 0.12).abs() < 1e-4, "a contrast hides {hidden} on a flat");
        assert!((finish.metal - (1.0 - hidden)).abs() < 1.0 / 255.0, "{finish:?}");
        assert!((finish.flake - finish.metal).abs() < 1.0 / 255.0, "{finish:?}");
        // Deeper in a crease the film hides more.
        let pooled = FinishAmounts::from_bytes(finish_voxel(
            [(&gold, [200, 160, 40, 255]), (&contrast, [40, 90, 150, 255])].into_iter(),
            1.0,
        ));
        assert!(pooled.metal < finish.metal, "{pooled:?} against {finish:?}");
    }

    /// Chrome half over a metallic is a metal half flakes, its roughness
    /// half way between the two.
    #[test]
    fn chrome_half_over_a_metallic_is_between_them() {
        let half = FinishAmounts::pure(Finish::Metallic).laid(Laid::Metal { flakes: false }, 0.5);
        assert_eq!(half.metal, 1.0);
        assert!((half.flake - 0.5).abs() < 1e-6);
        let between = (Finish::Metallic.roughness_and_metal().0
            + Finish::Chrome.roughness_and_metal().0)
            / 2.0;
        assert!((half.metal_roughness() - between).abs() < 1e-6);
    }

    /// A varnish is clear: the metal under it stays metal, as rough as the
    /// coat over it.
    #[test]
    fn a_varnish_over_a_metal_leaves_it_metal() {
        let gloss = FinishAmounts::pure(Finish::Metallic)
            .laid(Laid::Clear { roughness: Finish::Gloss.roughness_and_metal().0 }, 1.0);
        assert_eq!(gloss.metal, 1.0);
        let (rough, metal) = gloss.roughness_and_metal(0.9);
        assert_eq!(metal, 1.0);
        assert!((rough - Finish::Gloss.roughness_and_metal().0).abs() < 1e-6);
    }

    /// A blended cell is its corners weighed by where the vertex is in it,
    /// its coat's roughness by how much coat each has.
    #[test]
    fn a_blended_cell_is_the_mean_of_its_corners() {
        let mut field = PaintField::default();
        let gloss = FinishAmounts::pure(Finish::Gloss).to_bytes();
        for x in 0..2 {
            for y in 0..2 {
                field.write(IVec3::new(x, y, 0), gloss);
            }
        }
        let mut out = Vec::new();
        let coord = BrickCoord::containing(IVec3::ZERO);
        let middle = [Vec3::splat(0.5)];
        finish_weighted_at_cells(&field, coord, &[IVec3::ZERO], &middle, &mut out);
        assert_eq!(out, vec![[0, 0, 128, gloss[3]]]);
        // By where the vertex is: at the cell's coated face, all coat.
        out.clear();
        finish_weighted_at_cells(
            &field,
            coord,
            &[IVec3::ZERO],
            &[Vec3::new(0.3, 0.6, 0.0)],
            &mut out,
        );
        assert_eq!(out, vec![gloss]);
        let sampled = finish_sampled(&field, Vec3::new(0.5, 0.5, 0.25));
        assert!((sampled.coat - 0.75).abs() < 1e-5, "{sampled:?}");
        assert!((sampled.coat_roughness - f32::from(gloss[3]) / 255.0).abs() < 1e-5);
    }

    proptest! {
        /// A film at any coverage over any finish leaves at least what the
        /// film does not hide of each amount.
        #[test]
        fn a_film_leaves_what_it_does_not_hide(
            under in amounts(), k in 0.0f32..=1.0, crease in -1.0f32..=1.0,
            film in prop_oneof![Just(Blend::Glaze), Just(Blend::Wash), Just(Blend::Contrast)],
        ) {
            let hidden = film.hides(crease);
            let over = under.laid(Laid::of(&meta(film, false, false), [1, 2, 3, 255], crease), k);
            let kept = 1.0 - hidden;
            prop_assert!(over.metal >= under.metal * kept - 1e-5);
            prop_assert!(over.flake >= under.flake * kept - 1e-5);
            prop_assert!(over.coat >= under.coat * kept - 1e-5);
        }

        /// A full coat of plain paint hides every finish under it.
        #[test]
        fn a_full_normal_coat_hides_the_finish(under in amounts()) {
            let over = under.laid(Laid::of(&meta(Blend::Normal, false, false), [9, 9, 9, 255], 0.0), 1.0);
            prop_assert!(over.is_none(), "{:?}", over);
        }

        /// Less coverage of a layer never moves the finish further than
        /// more does, for any layer over any finish.
        #[test]
        fn less_coverage_moves_it_less(
            under in amounts(), how in laid(), less in 0.0f32..=1.0, more in 0.0f32..=1.0,
        ) {
            let (less, more) = (less.min(more), less.max(more));
            let a = apart(under, under.laid(how, less));
            let b = apart(under, under.laid(how, more));
            prop_assert!(a <= b + 1e-5, "{} at {} against {} at {}", a, less, b, more);
        }

        /// A layer that is hidden, or has no paint, changes nothing.
        #[test]
        fn a_hidden_layer_changes_nothing(
            colour in any::<[u8; 3]>(), coverage in 1u8..=255, blend in 0usize..7,
            metal in any::<bool>(), chrome in any::<bool>(),
        ) {
            let gold = meta(Blend::Normal, true, false);
            let over = LayerMeta { opacity: 0.0, ..meta(Blend::ALL[blend], metal, chrome) };
            let [r, g, b] = colour;
            let with = finish_voxel([(&gold, [200, 160, 40, 255]), (&over, [r, g, b, coverage])].into_iter(), 0.3);
            let without = finish_voxel([(&gold, [200, 160, 40, 255])].into_iter(), 0.3);
            prop_assert_eq!(with, without);
            let bare = meta(Blend::ALL[blend], metal, chrome);
            let none = finish_voxel([(&gold, [200, 160, 40, 255]), (&bare, [r, g, b, 0])].into_iter(), 0.3);
            prop_assert_eq!(none, without);
        }

        /// Bytes read back as what they were, and every finish's bytes
        /// keep its rules: no more flake than metal, no roughness with no
        /// coat.
        #[test]
        fn bytes_round_trip(bytes in any::<[u8; 4]>()) {
            let amounts = FinishAmounts::from_bytes(bytes);
            let again = amounts.to_bytes();
            prop_assert!(again[1] <= again[0]);
            prop_assert_eq!(FinishAmounts::from_bytes(again).to_bytes(), again);
        }
    }
}
