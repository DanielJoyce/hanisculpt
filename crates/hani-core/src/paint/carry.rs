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

use super::field::{BARE, PaintBrick, PaintField, Rgba, bricks_between, local_of};
use crate::brick::{BrickCoord, NARROW_BAND};
use crate::tally::{self, Part};
use crate::volume::plan::Visit;
use crate::volume::{Bits, Held, Near, Volume, voxels};

/// How far along the normal a new voxel looks for paint, in voxels: the
/// band's depth either way and one over, so a voxel at the band's far side
/// finds the one the stroke started from. Less than a brick, so what a
/// voxel can find is in its own brick or one beside it.
const REACH: i32 = NARROW_BAND as i32 * 2 + 1;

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
        let found: Vec<Carried> = coords
            .par_iter()
            .filter(|_| goes_on())
            .flat_map_iter(|coord| self.carried_into(*coord, &of, &wanted, &fields))
            .collect();
        if found.is_empty() || !goes_on() {
            return 0;
        }
        self.edit_each_layer(|volume, layer| {
            let mut visits: Vec<_> =
                found.iter().filter(|found| found.layer == layer).map(Carried::visit).collect();
            volume.edit_paint_bricks(&mut visits, |paint, _, index, _, held, _, _| {
                paint
                    .binary_search_by_key(&index, |(index, _)| *index)
                    .map_or(held, |at| paint[at].1)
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
    /// costs a look at each brick's neighbours and nothing more.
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
        let mut layers: Vec<(Near<Option<&PaintBrick>>, Carried)> = fields
            .iter()
            .enumerate()
            .map(|(layer, field)| {
                let near = Near::round(coord, |coord| field.brick(coord));
                (near, Carried { layer, coord, paint: Vec::new() })
            })
            .filter(|(near, _)| near.any(|brick| brick.is_some()))
            .collect();
        if layers.is_empty() {
            return Vec::new();
        }
        let Some(new) = of(self, coord) else {
            return Vec::new();
        };
        let field = self.field_near(coord);
        for index in voxels(&new) {
            let voxel = coord.origin() + local_of(index);
            // Once for every layer: the field is the same under all of them.
            let mut out = None;
            for (near, carried) in &mut layers {
                if paint_at(near, voxel)[3] != 0 {
                    continue;
                }
                let out = *out.get_or_insert_with(|| {
                    if wanted(voxel) { way_out(&field, voxel) } else { Vec3::ZERO }
                });
                if out == Vec3::ZERO {
                    break;
                }
                carried.paint.extend(paint_along(near, voxel, out).map(|rgba| (index, rgba)));
            }
        }
        layers
            .into_iter()
            .map(|(_, carried)| carried)
            .filter(|carried| !carried.paint.is_empty())
            .collect()
    }
}

/// Which way is out at `voxel`, by central differences of the field, unit
/// length; nought where the field is flat.
fn way_out(field: &Near<Held<'_>>, voxel: IVec3) -> Vec3 {
    let along = |axis: IVec3| field.distance(voxel + axis) - field.distance(voxel - axis);
    Vec3::new(along(IVec3::X), along(IVec3::Y), along(IVec3::Z)).normalize_or_zero()
}

#[inline]
fn paint_at(near: &Near<Option<&PaintBrick>>, voxel: IVec3) -> Rgba {
    let (brick, index) = near.of(voxel);
    brick.map_or(BARE, |brick| brick.rgba_at(index))
}

/// The paint of the nearest painted voxel along the normal through `voxel`,
/// the nearer side first at each step, inward before outward at the same
/// distance.
fn paint_along(near: &Near<Option<&PaintBrick>>, voxel: IVec3, out: Vec3) -> Option<Rgba> {
    (1..=REACH).find_map(|step| {
        [-1.0_f32, 1.0].into_iter().find_map(|side| {
            let at = (voxel.as_vec3() + out * (side * step as f32)).round().as_ivec3();
            let held = paint_at(near, at);
            (held[3] != 0).then_some(held)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brick::{INSIDE, OUTSIDE};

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
}
