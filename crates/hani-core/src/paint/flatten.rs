// SPDX-License-Identifier: AGPL-3.0-only

//! Flattening a stack of layers so that it looks as it did: its colour,
//! and its finish, metal, flakes and varnish.
//!
//! # What it was, and why it lost the metal
//!
//! A flatten put the colour of every shown layer together into one plain
//! layer, "Paint", and kept every varnish as a layer over it. A layer's
//! metal is not in its paint: it is a flag on the layer
//! ([`LayerMeta::metal`], with [`LayerMeta::chrome`]), and the finish of a
//! voxel is put together from the flags of the layers over it
//! ([`super::finish`]). One plain layer has neither flag, so every metal
//! in the stack became plain paint of its colour: the maintainer's gold
//! horn lost its sparkle (issue 240: "Flatten layers removes most of the
//! metallic effect").
//!
//! # What it is now
//!
//! The colour is put together as it was. The finish is put together too,
//! voxel by voxel, as the amounts the shader draws by
//! ([`FinishAmounts`]: how much is metal, how much of that is a metallic
//! paint's flakes, how much is under a varnish and how rough that is), and
//! laid back on as few layers as hold it:
//!
//! - **Paint**, plain, the colour where it is not metal;
//! - **Metal**, a metal layer of flakes, and **Chrome**, a chrome one, each
//!   of the same colour, as much of each as there was of it. Three layers
//!   of one colour over each other are that colour, so the colour does not
//!   move; the coverage is shared out between them so that the whole of it
//!   is what it was;
//! - **the varnishes**, as they were, when nothing but varnish lay over
//!   them; otherwise a varnish put together again from the amounts, on two
//!   layers ("Varnish" and "Varnish 2") whose finishes either side of each
//!   voxel's roughness give it.
//!
//! A layer is metal or not, so a stack with metal in it flattens to two or
//! three layers and not one; one without flattens as it always did.
//!
//! # What is not kept
//!
//! - **Pooling.** A wash, a contrast or a glaze over anything is put
//!   together as on a flat (a crease of nought), its colour and how much of
//!   a metal under it it hides alike: as a merge has always done, and as
//!   the layers panel says.
//! - **Two metals blended in one voxel** are kept as what the shader draws,
//!   the share of flakes and of chrome, and not as which paint each was:
//!   the colour of the voxel is one colour, so a gold feathered into a
//!   silver is drawn as the blended colour, metal, as it was before.
//! - **A varnish laid with a metal's code**, which no tool lays, over clay
//!   with no paint: its metal is dropped, there being no colour to lay it
//!   in.
//!
//! Each amount is a byte, so what comes back differs from what was by a
//! level or two of 255 at most. `flattening_keeps_what_is_seen` holds it
//! to that for any stack.

use super::Finish;
use super::field::{BARE, PaintBrick, PaintField, Rgba};
use super::finish::{FinishAmounts, finish_voxel};
use super::layers::{Blend, LayerMeta, MAX_LAYERS, composite_voxel};
use crate::brick::{BRICK_VOXELS, BrickCoord};
use crate::progress::{Shared, Told};

/// What a stack flattens to.
pub(crate) struct Flattened {
    /// The paint of the plain layer at the bottom, "Paint".
    pub paint: PaintField,
    /// The layers over it, bottom to top.
    pub above: Vec<Above>,
}

/// A layer over the flattened paint.
pub(crate) struct Above {
    pub meta: LayerMeta,
    pub field: PaintField,
    /// Whether it is a layer of the stack kept as it was, with its id; a
    /// new one is given an id by the stack.
    pub kept: bool,
}

/// The stack, `metas` and `fields` bottom to top, flattened over a bare
/// surface of the colour `ground`. See the module's notes.
pub(crate) fn flatten(
    metas: &[LayerMeta],
    fields: &[&PaintField],
    ground: [u8; 3],
) -> Result<Flattened, TooManyLayers> {
    debug_assert_eq!(metas.len(), fields.len(), "a field for each layer");
    let shown = |meta: &LayerMeta| meta.visible && meta.opacity > 0.0;
    let varnish = |meta: &LayerMeta| meta.blend == Blend::Varnish;
    let any_metal = metas.iter().any(|meta| shown(meta) && meta.metal && !varnish(meta));

    // The varnishes are kept as they are when that gives the coat it had:
    // when no layer that is not a varnish has paint over the lowest shown
    // one, and none of them is laid with a metal's code.
    let lowest = metas.iter().position(|meta| shown(meta) && varnish(meta));
    let covered = lowest.is_some_and(|lowest| {
        metas
            .iter()
            .zip(fields)
            .skip(lowest + 1)
            .any(|(meta, field)| shown(meta) && !varnish(meta) && !field.is_empty())
    });
    let metal_coded = metas.iter().zip(fields).any(|(meta, field)| {
        shown(meta) && varnish(meta) && field.bricks().values().any(holds_a_metal_code)
    });
    let varnishes = metas.iter().filter(|meta| varnish(meta)).count();
    let generated = 1 + 2 * usize::from(any_metal);
    let room = generated + varnishes <= MAX_LAYERS;
    let keep = lowest.is_none() || (!covered && !metal_coded && room);

    let [paint, flakes, chrome, smoother, rougher] =
        put_together(metas, fields, !keep, ground, None).unwrap_or_default();
    let mut above = Vec::new();
    let new = |name: &str, meta: LayerMeta, field: PaintField| Above {
        meta: LayerMeta { name: name.to_string(), ..meta },
        field,
        kept: false,
    };
    if !flakes.is_empty() {
        let metal = LayerMeta { metal: true, ..LayerMeta::plain(0, "") };
        above.push(new("Metal", metal, flakes));
    }
    if !chrome.is_empty() {
        let chrome_meta = LayerMeta { metal: true, chrome: true, ..LayerMeta::plain(0, "") };
        above.push(new("Chrome", chrome_meta, chrome));
    }
    let varnish_meta = LayerMeta { blend: Blend::Varnish, ..LayerMeta::plain(0, "") };
    if !smoother.is_empty() {
        above.push(new("Varnish", varnish_meta.clone(), smoother));
    }
    if !rougher.is_empty() {
        above.push(new("Varnish 2", varnish_meta, rougher));
    }
    // The varnishes: every one kept, or, put together again above, those
    // hidden, which showed nothing and are the user's to show again.
    for (meta, field) in metas.iter().zip(fields) {
        if varnish(meta) && (keep || !shown(meta)) {
            above.push(Above { meta: meta.clone(), field: (*field).clone(), kept: true });
        }
    }
    // Nothing is dropped to make room: a flatten that would need more
    // layers than a body holds is refused (found in review: hidden
    // varnishes past the limit were left out without a word).
    let needed = 1 + above.len();
    if needed > MAX_LAYERS {
        return Err(TooManyLayers(needed));
    }
    Ok(Flattened { paint, above })
}

/// The stack put together as the five fields of [`Laid`], bottom to top: the
/// paint, the flakes, the chrome, and, where `varnishes` are asked for, the
/// coat as the two that give it. `None` where it was stopped.
pub(crate) fn put_together(
    metas: &[LayerMeta],
    fields: &[&PaintField],
    varnishes: bool,
    ground: [u8; 3],
    told: Told<'_>,
) -> Option<[PaintField; 5]> {
    let shown = |meta: &LayerMeta| meta.visible && meta.opacity > 0.0;
    let varnish = |meta: &LayerMeta| meta.blend == Blend::Varnish;
    let mut coords: Vec<BrickCoord> =
        fields.iter().flat_map(|field| field.bricks().keys().copied()).collect();
    coords.sort_unstable_by_key(|coord| (coord.0.x, coord.0.y, coord.0.z));
    coords.dedup();

    // Each brick on its own, across every core, as the stack is put
    // together for drawing; and a voxel no shown layer has paint at is
    // left bare without being worked out, most of every brick, which is
    // nothing but the band round the surface. Both found needed in review,
    // when a flatten in release took twice main's.
    let shared = Shared::of(told, coords.len());
    let one_brick = |coord: &BrickCoord| -> Option<(BrickCoord, [Option<PaintBrick>; 5])> {
        if !Shared::takes_the_next(&shared) {
            return None;
        }
        let bricks: Vec<(&LayerMeta, &PaintBrick)> = metas
            .iter()
            .zip(fields)
            .filter(|(meta, _)| shown(meta))
            .filter_map(|(meta, field)| field.brick(*coord).map(|brick| (meta, brick)))
            .collect();
        if bricks.is_empty() {
            return None;
        }
        let finishers: Vec<&PaintBrick> = bricks
            .iter()
            .filter(|(meta, _)| meta.metal || varnish(meta))
            .map(|(_, brick)| *brick)
            .collect();
        let mut brick = BrickOut::default();
        for voxel in 0..BRICK_VOXELS {
            if bricks.iter().all(|(_, brick)| brick.rgba_at(voxel)[3] == 0) {
                continue;
            }
            let layers = || bricks.iter().map(|(meta, brick)| (*meta, brick.rgba_at(voxel)));
            let colour = composite_voxel(layers(), 0.0, ground);
            let finish = if finishers.iter().any(|brick| brick.rgba_at(voxel)[3] != 0) {
                FinishAmounts::from_bytes(finish_voxel(layers(), 0.0))
            } else {
                FinishAmounts::NONE
            };
            let [paint, flakes, chrome] = shared_out(colour, finish);
            brick.set(Out::Paint, voxel, paint);
            brick.set(Out::Flakes, voxel, flakes);
            brick.set(Out::Chrome, voxel, chrome);
            if varnishes {
                let [smoother, rougher] = coat_of(finish);
                brick.set(Out::Smoother, voxel, smoother);
                brick.set(Out::Rougher, voxel, rougher);
            }
        }
        Some((*coord, brick.done()))
    };
    let built: Vec<(BrickCoord, [Option<PaintBrick>; 5])> = {
        use rayon::prelude::*;
        coords.par_iter().filter_map(one_brick).collect()
    };
    if shared.is_some_and(|shared| !shared.goes_on()) {
        return None;
    }
    let mut out = Laid::default();
    for (coord, bricks) in built {
        for (brick, field) in bricks.into_iter().zip(&mut out.fields) {
            if let Some(brick) = brick {
                field.insert(coord, brick);
            }
        }
    }
    for field in &mut out.fields {
        field.collapse();
    }
    Some(out.fields)
}

/// A flatten refused: the layers it would need, more than a body holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooManyLayers(pub usize);

/// Whether a varnish's brick holds a metal's code anywhere it has paint.
pub(crate) fn holds_a_metal_code(brick: &PaintBrick) -> bool {
    (0..BRICK_VOXELS).any(|voxel| Finish::held(brick.rgba_at(voxel)).is_some_and(Finish::is_metal))
}

/// A byte of an amount, 0..=1.
fn byte(amount: f32) -> u8 {
    (amount.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// One voxel's colour, `[r, g, b, coverage]`, and finish, shared out over
/// a plain layer, a metal layer of flakes and a chrome one, each of that
/// colour, so that laid over each other they are that colour at that
/// coverage, `finish.metal` of it metal and `finish.flake` of that flakes.
///
/// Chrome is laid last, over the flakes: chrome at `k2` over flakes at
/// `k1` leaves flakes `k1 (1 - k2)` and metal that and `k2`. So `k2` is
/// the chrome, `M - F`, and `k1` is `F / (1 - k2)`. Together they cover
/// `1 - (1 - k1)(1 - k2)`, which is `M`, and the plain layer under them
/// the rest of the coverage: `a1` with `1 - (1 - a1)(1 - M) = a`.
#[contracts::debug_ensures(ret.iter().all(|rgba| rgba[3] != 0 || *rgba == BARE))]
fn shared_out(colour: Rgba, finish: FinishAmounts) -> [Rgba; 3] {
    let metal = finish.metal.clamp(0.0, 1.0);
    if metal <= 0.0 || colour[3] == 0 {
        // No metal, or none that has a colour to be laid in: a varnish
        // laid with a metal's code over bare clay. See the module's notes.
        return [colour, BARE, BARE];
    }
    let flake = finish.flake.clamp(0.0, metal);
    let chrome = byte(metal - flake);
    let k2 = f32::from(chrome) / 255.0;
    let flakes = if k2 < 1.0 { byte(flake / (1.0 - k2)) } else { 0 };
    let k1 = f32::from(flakes) / 255.0;
    // What the metal layers leave of what is under them, as laid.
    let rest = (1.0 - k1) * (1.0 - k2);
    let a = f32::from(colour[3]) / 255.0;
    // Within a level of it they are the whole of it, and the plain layer is
    // left bare: the rounding of three bytes would lay a brick of paint that
    // nobody can see, and make three layers of two (issue 557).
    let short = rest >= 1.0 || a - (1.0 - rest) > 1.0 / 255.0;
    let plain = if short && rest > 0.0 { byte(1.0 - (1.0 - a) / rest) } else { 0 };
    let [r, g, b, _] = colour;
    let of = |coverage: u8| if coverage == 0 { BARE } else { [r, g, b, coverage] };
    [of(plain), of(flakes), of(chrome)]
}

/// The varnishes that give a voxel the coat of `finish`, on two layers, the
/// smoother of two finishes under the rougher: the two finishes either side
/// of the coat's roughness, each by its share of it. The smoother at `kA`
/// and the rougher over it at `kB` give a coat of `kA (1 - kB) + kB` as
/// rough as `rA` and `rB` weighed by `kA (1 - kB)` and `kB`
/// (`FinishAmounts::laid`, `Laid::Clear`): so `kB` is the coat times the
/// rougher's share, `w`, and `kA` is the coat times `1 - w`, over `1 - kB`.
fn coat_of(finish: FinishAmounts) -> [Rgba; 2] {
    let coat = finish.coat.clamp(0.0, 1.0);
    if coat <= 0.0 {
        return [BARE, BARE];
    }
    let rough = finish.coat_roughness;
    let clear = [Finish::Gloss, Finish::Satin, Finish::Matte];
    let roughness = |finish: Finish| finish.roughness_and_metal().0;
    let varnish = |finish: Finish, amount: f32| finish.coat(byte(amount));
    // One of the three, within the level a byte of roughness is out by, is
    // laid whole on the one layer: satin's reads back a little rougher than
    // it is, and took a second layer for a 255th of a coat of matte; and a
    // gloss that a paint half hides reads back a level off (issue 557).
    let is = |one: &Finish| byte(roughness(*one)).abs_diff(byte(rough)) <= 1;
    if let Some(one) = clear.into_iter().find(is) {
        return [varnish(one, coat), BARE];
    }
    if rough <= roughness(Finish::Gloss) {
        return [varnish(Finish::Gloss, coat), BARE];
    }
    if rough >= roughness(Finish::Matte) {
        return [varnish(Finish::Matte, coat), BARE];
    }
    let pair = clear
        .windows(2)
        .find(|pair| rough <= roughness(pair[1]))
        .map_or([Finish::Satin, Finish::Matte], |pair| [pair[0], pair[1]]);
    let (low, high) = (roughness(pair[0]), roughness(pair[1]));
    let share = ((rough - low) / (high - low)).clamp(0.0, 1.0);
    let rougher = coat * share;
    let smoother = if rougher < 1.0 { coat * (1.0 - share) / (1.0 - rougher) } else { 0.0 };
    [varnish(pair[0], smoother), varnish(pair[1], rougher)]
}

/// The five fields a flatten lays: the paint, the flakes, the chrome and
/// the two varnishes put together again.
#[derive(Default)]
struct Laid {
    fields: [PaintField; 5],
}

#[derive(Clone, Copy)]
enum Out {
    Paint,
    Flakes,
    Chrome,
    Smoother,
    Rougher,
}

/// One brick of each of the five while it is worked out, made only where
/// something is laid. Plain voxels, since a [`PaintBrick`] is asked for its
/// own once a brick and never once a voxel.
#[derive(Default)]
struct BrickOut {
    voxels: [Option<Box<[Rgba]>>; 5],
}

impl BrickOut {
    fn set(&mut self, out: Out, voxel: usize, rgba: Rgba) {
        let slot = &mut self.voxels[out as usize];
        if rgba == BARE && slot.is_none() {
            return;
        }
        slot.get_or_insert_with(|| vec![BARE; BRICK_VOXELS].into())[voxel] = rgba;
    }

    fn done(self) -> [Option<PaintBrick>; 5] {
        self.voxels.map(|voxels| {
            let voxels = voxels?;
            let mut brick = PaintBrick::dense_filled(BARE);
            brick.open().copy_from_slice(&voxels);
            Some(brick)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::layers::CLAY;
    use super::*;
    use proptest::prelude::*;

    /// A whole coat of metal over a whole colour: every finish shared out
    /// and laid back is the finish it was, to a level, and the colour does
    /// not move.
    #[test]
    fn a_voxel_shared_out_is_what_it_was() {
        let colour = [200, 160, 40, 255];
        for (metal, flake) in [(1.0, 1.0), (1.0, 0.0), (1.0, 0.5), (0.6, 0.6), (0.3, 0.1)] {
            let finish = FinishAmounts { metal, flake, ..FinishAmounts::NONE };
            let [plain, flakes, chrome] = shared_out(colour, finish);
            let metas = [
                LayerMeta::plain(0, "Paint"),
                LayerMeta { metal: true, ..LayerMeta::plain(1, "Metal") },
                LayerMeta { metal: true, chrome: true, ..LayerMeta::plain(2, "Chrome") },
            ];
            let layers = || metas.iter().zip([plain, flakes, chrome]);
            let back = FinishAmounts::from_bytes(finish_voxel(layers(), 0.0));
            assert!((back.metal - metal).abs() <= 2.0 / 255.0, "{finish:?} came back {back:?}");
            assert!((back.flake - flake).abs() <= 2.0 / 255.0, "{finish:?} came back {back:?}");
            assert_eq!(composite_voxel(layers(), 0.0, CLAY), colour, "{finish:?}");
        }
    }

    /// A thin coat that is metal through and through leaves the plain layer
    /// bare, at every coverage and every share of flakes, though its amounts
    /// are bytes: a level's rounding made two layers of metal three.
    #[test]
    fn metal_through_and_through_leaves_no_plain_paint() {
        for coverage in 1u8..=255 {
            for flake in 0..=coverage {
                let share = |byte: u8| f32::from(byte) / 255.0;
                let finish = FinishAmounts {
                    metal: share(coverage),
                    flake: share(flake),
                    ..FinishAmounts::NONE
                };
                let [plain, ..] = shared_out([200, 160, 40, coverage], finish);
                assert_eq!(plain, BARE, "{flake} of flakes in {coverage}");
            }
        }
    }

    /// A coat of any roughness between gloss and matte, at any amount, is
    /// given back by the two varnishes either side of it.
    #[test]
    fn a_coat_is_given_back_by_two_varnishes() {
        let varnish = LayerMeta { blend: Blend::Varnish, ..LayerMeta::plain(0, "V") };
        for coat in [1.0, 0.7, 0.3] {
            for rough in [0.15, 0.3, 0.5, 0.7, 0.9] {
                let finish = FinishAmounts { coat, coat_roughness: rough, ..FinishAmounts::NONE };
                let [a, b] = coat_of(finish);
                let back = FinishAmounts::from_bytes(finish_voxel(
                    [(&varnish, a), (&varnish, b)].into_iter(),
                    0.0,
                ));
                assert!((back.coat - coat).abs() <= 2.0 / 255.0, "{finish:?} came back {back:?}");
                assert!(
                    (back.coat_roughness - rough).abs() <= 2.0 / 255.0,
                    "{finish:?} came back {back:?}"
                );
            }
        }
    }

    proptest! {
        /// Any colour and any metal no more than its coverage, shared out,
        /// comes back to two levels, and its colour exactly.
        #[test]
        fn any_voxel_shared_out_comes_back(
            rgb in any::<[u8; 3]>(), coverage in 1u8..=255, metal in 0.0f32..=1.0,
            flaky in 0.0f32..=1.0,
        ) {
            let a = f32::from(coverage) / 255.0;
            let metal = metal * a;
            let finish = FinishAmounts { metal, flake: metal * flaky, ..FinishAmounts::NONE };
            let colour = [rgb[0], rgb[1], rgb[2], coverage];
            let parts = shared_out(colour, finish);
            let metas = [
                LayerMeta::plain(0, "Paint"),
                LayerMeta { metal: true, ..LayerMeta::plain(1, "Metal") },
                LayerMeta { metal: true, chrome: true, ..LayerMeta::plain(2, "Chrome") },
            ];
            let layers = || metas.iter().zip(parts);
            let back = composite_voxel(layers(), 0.0, CLAY);
            prop_assert_eq!(&back[..3], &colour[..3]);
            prop_assert!(back[3].abs_diff(coverage) <= 1, "{:?} for {:?}", back, colour);
            let amounts = FinishAmounts::from_bytes(finish_voxel(layers(), 0.0));
            prop_assert!((amounts.metal - metal).abs() <= 2.5 / 255.0, "{:?}", amounts);
            prop_assert!((amounts.flake - metal * flaky).abs() <= 2.5 / 255.0, "{:?}", amounts);
        }
    }
}
