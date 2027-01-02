// SPDX-License-Identifier: AGPL-3.0-only

//! Paint carried onto the surface a sculpting stroke makes.
//!
//! Asked for by the maintainer on 2026-11-27: "if I am sculpting over a
//! painted voxel, try as much as possible to have the paint carry to the
//! new voxels instead of getting the unpainted surface color".
//!
//! Paint is held a voxel at a time through the narrow band (`field.rs`), so
//! a stroke that moves the surface less than the band's depth keeps it: the
//! voxels the surface moves onto were painted with it. Draw a stroke out
//! further than that, or carve deeper, and the surface reaches voxels the
//! band never held, which are bare, and the clay shows.
//!
//! So after a sculpting stroke's stamps, each voxel that has come into the
//! band since the stroke began and holds no paint takes the paint of the
//! nearest painted voxel along the surface's normal, inward or outward, in
//! every layer. Only a voxel new to the band, so the edge of a painted
//! patch the stroke passes beside does not creep sideways: a voxel that was
//! in the band before the stroke keeps what it held, bare or not. Along the
//! normal only, so the paint comes from the column of the band the new
//! voxel stands on, which is where the material it is made of came from.
//!
//! A Move takes its paint along, and what it asks is the same of the material
//! in place of the voxel: a voxel is given paint if what is in it now came
//! from out of the band, though the voxel itself was in the band before
//! (`carry_paint_where`, and `brush/move_stroke.rs`).

use glam::{IVec3, Vec3};
use rayon::prelude::*;

use super::field::{PaintField, Rgba, bricks_between, local_of};
use crate::brick::{BRICK_DIM, BrickCoord, NARROW_BAND};
use crate::brush::facing::Side;
use crate::surface::gradient;
use crate::tally::{self, Part};
use crate::volume::plan::Visit;
use crate::volume::{Bits, Held, MIDDLE, NO_BITS, Near, Place, Volume, row_of, voxels, worn};

/// How far along the normal a new voxel looks for paint, in voxels: the
/// band's depth either way and one over, so a voxel at the band's far side
/// finds the one the stroke started from. Less than a brick, so what a
/// voxel can find is in its own brick or one beside it.
const REACH: i32 = NARROW_BAND as i32 * 2 + 1;

/// How many bricks are searched at the least before the search is shared out
/// across the cores: handing a few round costs more than looking through them.
///
/// Measured on a coated ball at a tenth of a millimetre a voxel, three stamps
/// of Draw, medians of 40 by turns, on 4 cores under a load of 1.5 to 2.7: a
/// box of 1 brick took 0.12 ms shared out and 0.01 on one core, 8 bricks 0.61
/// and 0.33, 18 bricks 0.78 and 0.63, 27 bricks 1.29 and 1.39 for a brush of
/// 18 voxels and 1.54 and 2.23 for one of 24, and 125 bricks 3.5 and 7.1.
const ACROSS_FROM: usize = 27;

/// How many voxels of a brick look for paint in a layer at the least before
/// it is worked out which have any in reach: that reads up to 6,348 rows of
/// the layer however few they are, and a few find out sooner for themselves.
///
/// Measured over strokes on a painted model (issue 935), ms in the search:
/// Draw at 3 mm took 650 to 743 with it always worked out, 99 to 271 from 256,
/// 1,024 or 4,096 voxels and 146 to 166 with it never. Inflate at 12 mm took
/// 1,409 to 1,582, 1,230 to 1,467 and 2,006 to 2,065.
const REACH_FROM: u32 = 1024;

/// The paint found for the new voxels of one brick in one layer.
struct Carried {
    layer: usize,
    coord: BrickCoord,
    /// Each voxel's index in the brick, in order, and its paint.
    paint: Vec<(usize, Rgba)>,
}

impl Carried {
    /// The box round what was found, to be written with it.
    fn visit(&self) -> Visit<&[(usize, Rgba)]> {
        let origin = self.coord.origin();
        let (lo, hi) = self.paint.iter().fold((IVec3::MAX, IVec3::MIN), |(lo, hi), (index, _)| {
            let voxel = origin + local_of(*index);
            (lo.min(voxel), hi.max(voxel))
        });
        Visit { coord: self.coord, lo, hi, state: &self.paint }
    }
}

impl Volume {
    /// Carry paint onto the voxels in `lo..=hi` that have come into the
    /// band since the open stroke began and hold none. See the module
    /// documentation. The number of voxels given paint, over every layer.
    pub fn carry_paint_onto_new_surface(&mut self, lo: IVec3, hi: IVec3) -> usize {
        self.carry_paint_while(lo, hi, || true)
    }

    /// That, of a body that nobody wants once `goes_on` is false: it is asked
    /// at each brick, and what is not carried by then is not.
    pub(crate) fn carry_paint_while(
        &mut self,
        lo: IVec3,
        hi: IVec3,
        goes_on: impl Fn() -> bool + Sync,
    ) -> usize {
        let new = |volume: &Volume, coord| volume.new_in_band(coord, lo, hi);
        self.carry_paint_to(lo, hi, new, |_| true, goes_on)
    }

    /// Carry paint onto the voxels in `lo..=hi` that are in the band, hold
    /// none, and whose material the open stroke brought from out of the band,
    /// as `from_outside` says of each. For a stroke that carries the paint it
    /// moves (`brush/move_stroke.rs`).
    pub(crate) fn carry_paint_where(
        &mut self,
        lo: IVec3,
        hi: IVec3,
        from_outside: impl Fn(IVec3) -> bool + Sync,
    ) -> usize {
        let band = |volume: &Volume, coord| volume.band_of(coord, lo, hi);
        self.carry_paint_to(lo, hi, band, from_outside, || true)
    }

    /// Carry paint onto those voxels of each brick from `lo` to `hi` that `of`
    /// hands out and `wanted` agrees to.
    fn carry_paint_to(
        &mut self,
        lo: IVec3,
        hi: IVec3,
        of: impl Fn(&Volume, BrickCoord) -> Option<Bits> + Sync,
        wanted: impl Fn(IVec3) -> bool + Sync,
        goes_on: impl Fn() -> bool + Sync,
    ) -> usize {
        let fields = self.layer_fields();
        if fields.iter().all(|field| field.is_empty()) {
            return 0;
        }
        let _scanning = tally::during(Part::Scanning);
        // All of it is found before any is written, so that nothing is
        // carried twice in one pass.
        let coords: Vec<_> =
            bricks_between(BrickCoord::containing(lo).0, BrickCoord::containing(hi).0).collect();
        let into = |coord: &BrickCoord| self.carried_into(*coord, &of, &wanted, &fields);
        let found: Vec<Carried> = if coords.len() < ACROSS_FROM {
            coords.iter().filter(|_| goes_on()).flat_map(into).collect()
        } else {
            coords.par_iter().filter(|_| goes_on()).flat_map_iter(into).collect()
        };
        if found.is_empty() || !goes_on() {
            return 0;
        }
        self.edit_each_layer(|volume, layer| {
            let mut visits: Vec<_> =
                found.iter().filter(|found| found.layer == layer).map(Carried::visit).collect();
            volume.edit_paint_bricks(&mut visits, |paint, _, index, _, held, _, _| {
                // The voxels come in the order of their indices, as the paint
                // is. One that can hold no paint is not among them.
                while let Some(((next, rgba), rest)) = paint.split_first()
                    && *next <= index
                {
                    *paint = rest;
                    if *next == index {
                        return *rgba;
                    }
                }
                held
            });
        });
        found.iter().map(|found| found.paint.len()).sum()
    }

    /// The paint that the new voxels of one brick, in the box `lo..=hi`, take
    /// in each layer that has some for them.
    ///
    /// What costs least is asked first. A brick the stroke has not changed
    /// has nothing new. One with no paint in it or beside it in any layer has
    /// none to be given: on a body painted in one place, a stroke elsewhere
    /// costs a look at each brick's neighbours and nothing more. Of the rest
    /// only the voxels that [`asking`] gives for some layer are walked.
    fn carried_into(
        &self,
        coord: BrickCoord,
        of: impl Fn(&Volume, BrickCoord) -> Option<Bits>,
        wanted: impl Fn(IVec3) -> bool,
        fields: &[&PaintField],
    ) -> Vec<Carried> {
        if !self.changed_by_stroke(coord) {
            return Vec::new();
        }
        let layers: Vec<_> = fields
            .iter()
            .map(|field| Near::round(coord, |coord| field.held(coord)))
            .enumerate()
            .filter(|(_, near)| near.any(|held| !is_bare(held)))
            .collect();
        if layers.is_empty() {
            return Vec::new();
        }
        let Some(new) = of(self, coord) else {
            return Vec::new();
        };
        let mut any = NO_BITS;
        let mut layers: Vec<_> = layers
            .into_iter()
            .filter_map(|(layer, near)| {
                let asking = asking(&near, &new)?;
                any.iter_mut().zip(&asking).for_each(|(any, asking)| *any |= asking);
                Some((near, asking, Carried { layer, coord, paint: Vec::new() }))
            })
            .collect();
        let field = self.field_near(coord);
        for index in voxels(&any) {
            let voxel = coord.origin() + local_of(index);
            let out = if wanted(voxel) { way_out(&field, voxel) } else { Vec3::ZERO };
            if out == Vec3::ZERO {
                continue;
            }
            // Once for every layer: the field is the same under all of them.
            let mut ways = Ways::from(&field, voxel, out);
            for (near, asking, carried) in &mut layers {
                if asking[index / BRICK_DIM] >> (index % BRICK_DIM) & 1 != 0 {
                    carried.paint.extend(ways.paint(near, &field).map(|rgba| (index, rgba)));
                }
            }
        }
        layers
            .into_iter()
            .map(|(_, _, carried)| carried)
            .filter(|carried| !carried.paint.is_empty())
            .collect()
    }
}

/// Whether a brick is bare throughout, as one that is not there is.
fn is_bare(held: Held<'_, Rgba>) -> bool {
    matches!(held, Held::Uniform(rgba) if rgba[3] == 0)
}

/// Which of the voxels `new` in the middle brick are to look for paint in a
/// layer: those that hold none there and, if they are [`REACH_FROM`] or more,
/// have some within [`REACH`] of them on every axis, past which none of them
/// looks. `None` where no voxel is.
///
/// A row of voxels at a time. On a model painted in many layers most new
/// voxels are near no paint of most of them, and each would read
/// 2 * [`REACH`] voxels to find that out.
fn asking(near: &Near<Held<'_, Rgba>>, new: &Bits) -> Option<Bits> {
    let bare = |brick: usize, line: usize| {
        let held = near.all()[brick];
        row_of(held, line, bare_in, is_bare(held))
    };
    let mut asking = *new;
    let mut count = 0;
    for (line, bits) in asking.iter_mut().enumerate().filter(|(_, bits)| **bits != 0) {
        *bits &= bare(MIDDLE, line);
        count += bits.count_ones();
    }
    if count < REACH_FROM {
        return (count != 0).then_some(asking);
    }
    let mut far = NO_BITS;
    worn(REACH as usize, &mut far, bare);
    let mut any = 0;
    for (bits, far) in asking.iter_mut().zip(&far) {
        *bits &= !far;
        any |= *bits;
    }
    (any != 0).then_some(asking)
}

/// The voxels of a row that hold no paint.
#[inline]
fn bare_in(row: &[Rgba; BRICK_DIM]) -> u32 {
    row.iter().enumerate().fold(0, |bits, (x, rgba)| bits | u32::from(rgba[3] == 0) << x)
}

/// Which way is out at `voxel`, of unit length; nought where the field is
/// flat.
fn way_out(field: &Near<Held<'_>>, voxel: IVec3) -> Vec3 {
    gradient(|voxel| field.distance(voxel), voxel).normalize_or_zero()
}

/// The voxels a new one looks for paint in, along the normal both ways: the
/// nearer side first at each step, inward before outward at the same distance.
///
/// Each way it stops at the first voxel of a surface turned away from this
/// one, by the rule a stamp's side goes by ([`Side::takes`]): that is the far
/// side of a thin wall, or the other side of a narrow gap, and its paint is
/// not this one's. Past the band the field is flat and faces no way, so a
/// surface raised by more than that still finds what it was raised from.
///
/// Until issue 773 it went on: a hundred stamps of Smooth on the bare face of
/// a painted wall of 9 voxels left 166 of its 1,211 voxels painted, and Draw
/// 50 of 4,025, where now there are none (measured).
///
/// Which way a surface faces is asked last, of no voxel past the paint that
/// was found, and once for every layer. Most searches find none, and asked at
/// every step it was most of what a stamp cost (issue 935).
struct Ways {
    own: Side,
    /// Each voxel, a step inward and then one outward, and where it is.
    at: [(IVec3, Place); 2 * REACH as usize],
    /// How many steps of each way are known to be on this side.
    clear: [usize; 2],
    /// Whether the step after those is known not to be.
    stopped: [bool; 2],
}

impl Ways {
    fn from<T: Copy>(near: &Near<T>, voxel: IVec3, out: Vec3) -> Self {
        let at = std::array::from_fn(|nth| {
            let step = (nth / 2 + 1) as f32;
            let step = if nth % 2 == 0 { -step } else { step };
            let at = nearest(voxel.as_vec3() + out * step);
            (at, near.place(at))
        });
        Ways { own: Side::at(out), at, clear: [0; 2], stopped: [false; 2] }
    }

    /// The paint of the nearest painted voxel of a layer on this side.
    fn paint(&mut self, near: &Near<Held<'_, Rgba>>, field: &Near<Held<'_>>) -> Option<Rgba> {
        (0..self.at.len()).find_map(|nth| {
            let held = near.held(self.at[nth].1);
            (held[3] != 0 && self.is_on_this_side(nth, field)).then_some(held)
        })
    }

    /// Whether voxel `nth` and every one before it on its way are.
    fn is_on_this_side(&mut self, nth: usize, field: &Near<Held<'_>>) -> bool {
        let (step, way) = (nth / 2, nth % 2);
        while self.clear[way] <= step && !self.stopped[way] {
            let (at, _) = self.at[2 * self.clear[way] + way];
            if self.own.takes(gradient(|voxel| field.distance(voxel), at)) <= 0.0 {
                self.stopped[way] = true;
            } else {
                self.clear[way] += 1;
            }
        }
        self.clear[way] > step
    }
}

/// The voxel nearest to a place given in voxels: `at.round().as_ivec3()`, a
/// half away from nought as there, without the call for each number that
/// `round` is on a processor taken to be no newer than x86-64 began.
#[inline]
fn nearest(at: Vec3) -> IVec3 {
    /// The number before a half: a half itself would take the number before
    /// it up to one.
    const ALMOST_HALF: f32 = 0.5_f32.next_down();
    (at + Vec3::splat(ALMOST_HALF).copysign(at)).as_ivec3()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brick::{BRICK_VOXELS, INSIDE, OUTSIDE};
    use crate::paint::field::BARE;

    const VOXEL: f32 = 0.5;

    /// A slab whose top is the plane z = `top`, in millimetres.
    fn slab(top: f32) -> Volume {
        let mut volume = Volume::new(VOXEL);
        let reach = Vec3::new(12.0, 12.0, 12.0);
        volume.edit_box(-reach, reach, move |position, _| {
            ((position.z - top) / VOXEL).clamp(INSIDE, OUTSIDE)
        });
        volume
    }

    /// Raise the slab's top to `top` inside a square of half side `half`,
    /// in the open stroke.
    fn raise(volume: &mut Volume, top: f32, half: f32) {
        let reach = Vec3::new(12.0, 12.0, 12.0);
        volume.edit_box(-reach, reach, move |position, held| {
            if position.x.abs() <= half && position.y.abs() <= half {
                ((position.z - top) / VOXEL).clamp(INSIDE, OUTSIDE)
            } else {
                held
            }
        });
    }

    const RED: Rgba = [200, 30, 20, 255];

    /// The voxel on the surface over `(x, y)`, in a slab whose top is `top`.
    fn on_top(x: f32, y: f32, top: f32) -> IVec3 {
        (Vec3::new(x, y, top) / VOXEL).round().as_ivec3()
    }

    /// Paint on a slab, the top then raised by more than the band in the
    /// middle: the raised top is painted as the slab was, and the slab
    /// beside it, never in the stroke's new band, is left as it was.
    #[test]
    fn a_raised_surface_takes_the_paint_it_was_raised_from() {
        let mut volume = slab(0.0);
        let box_lo = IVec3::splat(-24);
        let box_hi = IVec3::splat(24);
        // Red where |x| < 6, through the band; bare elsewhere.
        volume.edit_paint(
            box_lo,
            box_hi,
            |_, position, _, _| {
                if position.x.abs() < 6.0 { RED } else { BARE }
            },
        );
        volume.begin_stroke();
        // Raised 4 mm, eight voxels, past the band's three.
        raise(&mut volume, 4.0, 4.0);
        assert_eq!(volume.paint().at(on_top(0.0, 0.0, 4.0)), BARE, "the fixture kept the paint");
        let carried = volume.carry_paint_onto_new_surface(box_lo, box_hi);
        assert!(carried > 0);
        // The raised top, its middle and near its edge: red.
        for (x, y) in [(0.0, 0.0), (3.5, -3.5), (-3.0, 2.0)] {
            assert_eq!(volume.paint().at(on_top(x, y, 4.0)), RED, "at ({x}, {y})");
        }
        // Beside the raised square, where the slab is as it was: as it was.
        assert_eq!(volume.paint().at(on_top(5.0, 8.0, 0.0)), RED);
        assert_eq!(volume.paint().at(on_top(9.0, 0.0, 0.0)), BARE);
        let _ = volume.end_stroke();
    }

    /// The stroke's new band takes paint only where there is paint under
    /// it: a raised square half over a painted stripe is painted over the
    /// stripe and bare beside it, and nothing new is painted past the
    /// stripe's edge.
    #[test]
    fn paint_is_carried_along_the_normal_and_not_sideways() {
        let mut volume = slab(0.0);
        let box_lo = IVec3::splat(-24);
        let box_hi = IVec3::splat(24);
        volume.edit_paint(
            box_lo,
            box_hi,
            |_, position, _, _| {
                if position.x < 0.0 { RED } else { BARE }
            },
        );
        volume.begin_stroke();
        raise(&mut volume, 4.0, 4.0);
        volume.carry_paint_onto_new_surface(box_lo, box_hi);
        assert_eq!(volume.paint().at(on_top(-2.0, 0.0, 4.0)), RED);
        for x in [0.5_f32, 1.0, 2.0, 3.5] {
            assert_eq!(volume.paint().at(on_top(x, 0.0, 4.0)), BARE, "at x = {x}");
        }
        let _ = volume.end_stroke();
    }

    /// Told at the third brick that nobody wants the body, it looks into no
    /// more than were asked of before, and writes nothing.
    #[test]
    fn a_carry_that_is_stopped_asks_at_each_brick() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let mut volume = slab(0.0);
        let (lo, hi) = (IVec3::splat(-24), IVec3::splat(24));
        volume.edit_paint(lo, hi, |_, _, _, _| RED);
        volume.begin_stroke();
        raise(&mut volume, 4.0, 4.0);
        let mut carried = |stop_at: usize| {
            let (asked, looked) = (AtomicUsize::new(0), AtomicUsize::new(0));
            let of = |volume: &Volume, coord| {
                looked.fetch_add(1, Ordering::Relaxed);
                volume.new_in_band(coord, lo, hi)
            };
            let goes_on = || asked.fetch_add(1, Ordering::Relaxed) + 1 < stop_at;
            let given = volume.carry_paint_to(lo, hi, of, |_| true, goes_on);
            (given, looked.into_inner())
        };
        let (given, looked) = carried(3);
        assert_eq!(given, 0);
        assert!(looked <= 2, "looked into {looked}");
        let (given, looked) = carried(usize::MAX);
        assert!(given > 0 && looked > 2, "the fixture carries {given}, of {looked} bricks");
        let _ = volume.end_stroke();
    }

    /// A body with no paint at all is not looked at.
    #[test]
    fn nothing_is_carried_where_nothing_is_painted() {
        let mut volume = slab(0.0);
        volume.begin_stroke();
        raise(&mut volume, 4.0, 4.0);
        assert_eq!(volume.carry_paint_onto_new_surface(IVec3::splat(-24), IVec3::splat(24)), 0);
        let _ = volume.end_stroke();
    }

    /// A wall `thick` voxels through across z, its upper face painted.
    fn wall(thick: f32) -> Volume {
        let mut volume = Volume::new(VOXEL);
        volume.edit_box(Vec3::splat(-12.0), Vec3::splat(12.0), |at, _| {
            (at.z.abs() / VOXEL - thick * 0.5).clamp(INSIDE, OUTSIDE)
        });
        let side = IVec3::splat(24);
        volume.edit_paint(-side, side, |_, at, _, _| if at.z > 0.0 { RED } else { BARE });
        volume
    }

    /// Stamps on the bare face of a painted wall leave it bare: of a hundred of
    /// Smooth on a wall of 9 voxels, 166 of its 1,211 voxels were painted from
    /// the other face until issue 773.
    #[test]
    fn paint_does_not_come_through_a_wall() {
        use crate::brush::{Brush, BrushDirection, BrushKind, BrushScratch, Stamp};
        for thick in [7.0_f32, 9.0] {
            for kind in [BrushKind::Smooth, BrushKind::Draw] {
                let mut volume = wall(thick);
                let brush = Brush { kind, radius: 10.0, strength: 0.5, ..Brush::default() };
                let mut scratch = BrushScratch::new();
                for turn in 0..100 {
                    let round =
                        Vec3::new((turn as f32 * 2.4).cos(), (turn as f32 * 2.4).sin(), 0.0);
                    let at = round * 3.0 - Vec3::Z * thick * 0.5 * VOXEL;
                    let way = [BrushDirection::Add, BrushDirection::Subtract][turn % 2];
                    volume.begin_stroke();
                    brush.apply(&mut volume, &Stamp::new(at, -Vec3::Z, way), &mut scratch);
                    let (lo, hi) = volume.voxel_bounds(at - 11.0, at + 11.0);
                    volume.carry_paint_onto_new_surface(lo, hi);
                    let _ = volume.end_stroke();
                }
                let side = || -16..=16;
                let through: Vec<IVec3> = (-24..0)
                    .flat_map(|z| {
                        side().flat_map(move |y| side().map(move |x| IVec3::new(x, y, z)))
                    })
                    .filter(|at| volume.sample_voxel(*at).abs() <= 0.75)
                    .filter(|at| volume.paint().at(*at) != BARE)
                    .collect();
                assert_eq!(through, [], "{thick} voxels under {kind}");
            }
        }
    }

    /// Nor across a narrow gap: a face raised toward a painted one across from
    /// it stays bare.
    #[test]
    fn paint_does_not_cross_a_gap() {
        let two = |lower: f32| {
            move |at: Vec3, _: f32| {
                let at = at.z / VOXEL;
                (at - lower).min(4.0 - at).clamp(INSIDE, OUTSIDE)
            }
        };
        let mut volume = Volume::new(VOXEL);
        volume.edit_box(Vec3::splat(-12.0), Vec3::splat(12.0), two(-4.0));
        let side = IVec3::splat(24);
        volume.edit_paint(-side, side, |_, at, _, _| if at.z > 0.0 { RED } else { BARE });
        volume.begin_stroke();
        volume.edit_box(Vec3::splat(-12.0), Vec3::splat(12.0), two(-0.5));
        volume.carry_paint_onto_new_surface(-side, side);
        assert_eq!(volume.paint().at(IVec3::new(2, 3, 4)), RED, "the fixture's painted face");
        for z in [-2, -1, 0] {
            assert_eq!(volume.paint().at(IVec3::new(2, 3, z)), BARE, "at {z}");
        }
        let _ = volume.end_stroke();
    }

    /// The search gives the same shared out and on one core: a box of few
    /// bricks against the same in a box of many.
    #[test]
    fn a_small_box_is_searched_as_a_large_one_is() {
        let raised = |reach: i32| {
            let mut volume = slab(0.0);
            let all = IVec3::splat(24);
            volume.edit_paint(-all, all, |_, _, _, _| RED);
            volume.begin_stroke();
            raise(&mut volume, 4.0, 4.0);
            let side = IVec3::splat(reach);
            let (one, other) = (BrickCoord::containing(-side).0, BrickCoord::containing(side).0);
            let bricks = bricks_between(one, other).count();
            let given = volume.carry_paint_onto_new_surface(-side, side);
            let _ = volume.end_stroke();
            (bricks, given, volume)
        };
        let ((few, given, small), (many, too, large)) = (raised(24), raised(40));
        assert!(few < ACROSS_FROM && many >= ACROSS_FROM, "{few} and {many} bricks");
        assert!(given > 100 && given == too, "{given} and {too}");
        assert_eq!(small.paint().at(on_top(1.0, 1.0, 4.0)), RED);
        assert_eq!(
            crate::testing::painted_cells(&small, small.paint()),
            crate::testing::painted_cells(&large, large.paint())
        );
    }

    /// One painted voxel, a step from the brick it is searched from: of that
    /// brick's voxels only those it is within reach of look for paint, and
    /// none that holds some. Of a few voxels the reach is not worked out.
    #[test]
    fn only_a_bare_voxel_with_paint_in_reach_looks_for_it() {
        let coord = BrickCoord::new(0, 0, 0);
        let asked_of = |new: &Bits, painted: &[IVec3]| {
            let mut field = PaintField::default();
            for voxel in painted {
                field.write(*voxel, RED);
            }
            let near = Near::round(coord, |coord| field.held(coord));
            asking(&near, new)
        };
        let asked = |painted: &[IVec3]| asked_of(&[u32::MAX; _], painted);
        let (beside, held) = (IVec3::new(-1, 20, 31), IVec3::new(2, 20, 30));
        let found = asked(&[beside, held]).expect("some are in reach");
        for index in 0..BRICK_VOXELS {
            let voxel = local_of(index);
            let near = |at: IVec3| (voxel - at).abs().max_element() <= REACH;
            let asks = found[index / BRICK_DIM] >> (index % BRICK_DIM) & 1 != 0;
            assert_eq!(asks, voxel != held && (near(beside) || near(held)), "at {voxel}");
        }
        let past = IVec3::new(-1 - REACH, 20, 31);
        assert!(asked(&[past]).is_none(), "a step out of reach");
        let mut few = NO_BITS;
        few[3] = 1;
        assert_eq!(asked_of(&few, &[past]), Some(few), "one voxel finds out for itself");
    }

    /// Which way the surface faces is asked of no voxel until a layer has
    /// paint to give, then only as far as that paint, and not again for the
    /// next layer. To ask it at every step was most of what a stamp cost
    /// (issue 935).
    #[test]
    fn a_search_that_finds_no_paint_asks_no_slope() {
        let volume = slab(0.0);
        let voxel = on_top(0.0, 0.0, 1.0);
        let field = volume.field_near(BrickCoord::containing(voxel));
        let layer = |painted: Option<IVec3>| {
            let mut field = PaintField::default();
            painted.into_iter().for_each(|at| field.write(at, RED));
            field
        };
        let layers = [None, Some(3), Some(2)].map(|down| layer(down.map(|n| voxel - IVec3::Z * n)));
        let mut ways = Ways::from(&field, voxel, Vec3::Z);
        let asked = layers.each_ref().map(|layer| {
            let near = Near::round(BrickCoord::containing(voxel), |coord| layer.held(coord));
            (ways.paint(&near, &field), ways.clear, ways.stopped)
        });
        let none = [false; 2];
        assert_eq!(
            asked,
            [(None, [0, 0], none), (Some(RED), [3, 0], none), (Some(RED), [3, 0], none)]
        );
    }

    /// The number before a half is what adding a half itself would round up.
    #[test]
    fn the_number_before_a_half_is_rounded_to_nought() {
        let almost = 0.5_f32.next_down();
        assert_eq!(nearest(Vec3::new(almost, -almost, 0.5)), IVec3::new(0, 0, 1));
    }

    proptest::proptest! {
        /// The quick rounding is the one it stands for.
        #[test]
        fn the_nearest_voxel_is_the_one_round_says(
            whole in -70_000_i32..70_000,
            bits in 0_u32..40,
            part in -1.0_f32..1.0,
        ) {
            // A half and the numbers on either side of it, and any other.
            let half = f32::from_bits((whole as f32 + 0.5).to_bits() - 20 + bits);
            let at = Vec3::new(half, whole as f32 + part, part);
            proptest::prop_assert_eq!(nearest(at), at.round().as_ivec3());
        }
    }
}
