// SPDX-License-Identifier: AGPL-3.0-only

//! The write of the field, the mask and every layer of the paint in one pass,
//! for an edit that moves all three by one warp.
//!
//! Where a voxel's material comes from is the dear half of such an edit, and
//! it is the same place for all three. Written a grid at a time it was worked
//! out once for the field, again for the mask and again for each layer, and
//! the bricks of the box were planned as many times (issue 860). Here the
//! bricks are planned once, a voxel's source is worked out once, and what each
//! grid takes from there is written while it is at hand.
//!
//! **Each grid still visits what it would have visited alone.** The edit
//! answers for each of them which bricks it can change, how much of each and
//! which voxels it would leave ([`Brings`]), and a voxel is written in the
//! grids that asked for it and in no other. So the bounds of the three need
//! not be alike, a brick may be one value in one grid and hold detail in
//! another, and what is opened, recorded for undo and marked for the remesh is
//! what a pass over each grid opens, records and marks.
//!
//! The parts are those of the writes of one grid ([`super::side_write`]): a
//! brick is lifted out of its map, opened at its first change and put back
//! with the stroke's record of it. Nothing is kept from one edit to the next.

use glam::{IVec3, Vec3};
use rayon::prelude::*;

use crate::brick::{BRICK_DIM, Brick, BrickCoord, INSIDE, OUTSIDE, brick_index};
use crate::mask::{MaskBrick, resolved};
use crate::paint::field::{PaintBrick, PaintField, can_hold_paint, stored};
use crate::tally::{self, Grid, Part, Visited};

use super::altered::{Altered, Row};
use super::plan::{BrickPreview, BrickVerdict};
use super::settled::{Bits, NO_BITS};
use super::side_write::{GridBrick, Lifted, Opened};
use super::{Held, Volume};

/// An edit that says of a voxel where its material comes from.
pub(crate) trait Warps: Sync {
    /// Where that is.
    type Source: Copy;
    /// What the edit works out once a brick for all of its grids, which is
    /// let go with the brick.
    type Brick: Default;

    /// Where the material of `voxel`, which is at `position`, comes from, or
    /// `None` where the edit leaves every grid as it is.
    fn source(&self, voxel: IVec3, position: Vec3) -> Option<Self::Source>;
}

/// What such an edit brings to one of the grids. `layer` is the layer of the
/// paint, and nought for the field and the mask.
pub(crate) trait Brings<B: GridBrick>: Warps {
    /// What the edit can change of a brick of this grid. It may not answer
    /// [`BrickVerdict::OnlyNearDifferentNeighbours`].
    fn verdict(&self, layer: usize, preview: &BrickPreview<B::Value>) -> BrickVerdict;

    /// Set a bit in `lines` for each voxel of the brick that the edit would
    /// hand back what this grid holds there, `held` being what is stored.
    fn leave(
        &self,
        layer: usize,
        brick: &mut Self::Brick,
        coord: BrickCoord,
        held: Held<'_, B::Value>,
        lines: &mut Bits,
    );

    /// What this grid reads at `source`, for `voxel` to hold.
    fn brought(&self, layer: usize, voxel: IVec3, source: Self::Source) -> B::Value;
}

/// An inclusive box of voxels.
type Span = (IVec3, IVec3);

/// One brick of the plan: what is to be visited of it in each grid.
struct Planned {
    coord: BrickCoord,
    field: Option<Span>,
    mask: Option<Span>,
    /// By layer, and empty where no layer is visited.
    paint: Vec<Option<Span>>,
}

impl Planned {
    fn is_empty(&self) -> bool {
        self.field.is_none() && self.mask.is_none() && self.paint.is_empty()
    }
}

/// A brick of one grid, out of its map to be written.
struct Taken<B> {
    layer: usize,
    /// `None` for a brick of the field that is only read here, by the paint
    /// beside it.
    span: Option<Span>,
    lifted: Lifted<B>,
    altered: Altered,
}

impl<B: GridBrick> Taken<B> {
    fn new(layer: usize, span: Option<Span>, lifted: Lifted<B>) -> Self {
        Taken { layer, span, lifted, altered: Altered::NONE }
    }

    fn voxels(&self) -> i64 {
        self.span.map_or(0, |(lo, hi)| (hi - lo + IVec3::ONE).as_i64vec3().element_product())
    }
}

/// A brick of every grid that is written there.
struct Work {
    coord: BrickCoord,
    field: Taken<Brick>,
    mask: Option<Taken<MaskBrick>>,
    paint: Vec<Taken<PaintBrick>>,
}

/// One grid's brick while its rows are written beside the others'.
struct Side<'a, B: GridBrick> {
    layer: usize,
    span: Option<Span>,
    left: Bits,
    opened: Opened<'a, B>,
    altered: &'a mut Altered,
    visited: Visited,
    /// The row being written: the voxels of it to visit, a bit each, a copy of
    /// it that they are written in, and whether that changed anything. A copy,
    /// so that whether the brick has been opened is asked once a row and not at
    /// every voxel.
    wanted: u32,
    values: Row<B::Value>,
    changed: bool,
}

impl<'a, B: GridBrick> Side<'a, B> {
    fn of<E: Brings<B>>(
        edit: &E,
        brick: &mut E::Brick,
        coord: BrickCoord,
        taken: &'a mut Taken<B>,
    ) -> Self {
        let Taken { layer, span, lifted, altered } = taken;
        let mut left = NO_BITS;
        if span.is_some() && !super::shortcuts_off() {
            edit.leave(*layer, brick, coord, lifted.brick.held(), &mut left);
        }
        // With no record of the stroke's: nothing here asks what a voxel held
        // before it.
        let opened = Opened::of(lifted, None);
        let (visited, values) = (Visited::of(B::GRID), [B::ABSENT; BRICK_DIM]);
        let (layer, span) = (*layer, *span);
        Side { layer, span, left, opened, altered, visited, wanted: 0, values, changed: false }
    }

    /// Begin the row of the brick at `origin` that `start` is the first voxel
    /// of and `row` its index. The voxels of it that this grid visits.
    #[inline]
    fn begin(&mut self, origin: IVec3, start: IVec3, row: usize) -> u32 {
        self.wanted = 0;
        let Some((lo, hi)) = self.span else { return 0 };
        if start.y < lo.y || start.y > hi.y || start.z < lo.z || start.z > hi.z {
            return 0;
        }
        self.wanted = !self.left[row / BRICK_DIM] & bits_of(lo.x - origin.x, hi.x - origin.x);
        if self.wanted != 0 {
            let wanted = self.wanted;
            self.visited.add(|| wanted.count_ones() as usize);
            self.read(row);
        }
        self.wanted
    }

    #[inline]
    fn read(&mut self, row: usize) {
        self.values = self.opened.row(row);
    }

    /// Write one voxel of the row, and nothing if it holds `value` already.
    #[inline]
    fn put(&mut self, x: usize, value: B::Value) {
        if self.values[x] != value {
            self.values[x] = value;
            self.changed = true;
        }
    }

    #[inline]
    fn end(&mut self, start: IVec3, row: usize) {
        if std::mem::take(&mut self.changed) {
            let last = start.with_x(start.x + BRICK_DIM as i32 - 1);
            if !self.altered.holds(start, last) {
                self.altered.row(start, &self.opened.row(row), &self.values);
            }
            self.opened.put_row(row, &self.values);
        }
    }
}

impl Volume {
    /// Write the voxels of the inclusive box `lo..=hi` of the field, of the
    /// mask if `masked` and of every layer of the paint if `coloured`, each
    /// with what `edit` brings it from the one source it gives for all of
    /// them.
    ///
    /// The mask is brought resolved protection, as [`Volume::edit_mask`] is,
    /// and paint goes only where the field, as this leaves it, can hold some,
    /// as in [`Volume::edit_paint`]. What the open stroke has not recorded yet
    /// is recorded before it changes, and what changes is marked.
    pub(crate) fn edit_together<E>(
        &mut self,
        lo: IVec3,
        hi: IVec3,
        (masked, coloured): (bool, bool),
        edit: &E,
    ) where
        E: Brings<Brick> + Brings<MaskBrick> + Brings<PaintBrick>,
    {
        let _visiting = tally::during(Part::Visiting(Grid::Field));
        let planned = self.plan_together(lo, hi, (masked, coloured), edit);

        let mut works = Vec::with_capacity(planned.len());
        for Planned { coord, field, mask, .. } in &planned {
            let lifted = Lifted::out_of(&mut self.bricks, self.recorder.as_ref(), *coord);
            let recorder = self.mask_recorder.as_ref();
            let mask = mask.map(|span| Taken::new(0, Some(span), self.mask.lift(recorder, *coord)));
            let field = Taken::new(0, *field, lifted);
            works.push(Work { coord: *coord, field, mask, paint: Vec::new() });
        }
        if coloured {
            self.edit_each_layer(|volume, layer| {
                let (paint, recorder) = (&mut volume.paint, volume.paint_recorder.as_ref());
                for (work, planned) in works.iter_mut().zip(&planned) {
                    if let Some(Some(span)) = planned.paint.get(layer) {
                        let lifted = paint.lift(recorder, work.coord);
                        work.paint.push(Taken::new(layer, Some(*span), lifted));
                    }
                }
            });
        }

        let (voxel_size, inverted) = (self.voxel_size, self.mask.inverted());
        let write = |work: &mut Work| write_together(edit, work, voxel_size, inverted);
        // As soon as any one of them would go across the cores by itself.
        let across = works.len() > 1
            && !super::shortcuts_off()
            && (works.iter().map(|work| work.field.voxels()).sum::<i64>() >= Brick::ACROSS_FROM
                || works.iter().flat_map(|work| &work.mask).map(Taken::voxels).sum::<i64>()
                    >= MaskBrick::ACROSS_FROM
                || works.iter().flat_map(|work| &work.paint).map(Taken::voxels).sum::<i64>()
                    >= PaintBrick::ACROSS_FROM);
        if across {
            works.par_iter_mut().for_each(write);
        } else {
            works.iter_mut().for_each(write);
        }

        if coloured {
            self.edit_each_layer(|volume, layer| {
                for work in &mut works {
                    // Lifted a layer after the other, so they are in order.
                    if work.paint.first().is_some_and(|taken| taken.layer == layer) {
                        let Taken { lifted, altered, .. } = work.paint.remove(0);
                        let recorder = volume.paint_recorder.as_mut();
                        volume.paint.put_back(recorder, work.coord, lifted);
                        volume.paint_altered(altered);
                    }
                }
            });
        }
        for Work { coord, field, mask, .. } in works {
            field.lifted.put_back(&mut self.bricks, self.recorder.as_mut(), coord);
            self.field_altered(coord, field.altered);
            if let Some(Taken { lifted, altered, .. }) = mask {
                self.mask.put_back(self.mask_recorder.as_mut(), coord, lifted);
                self.mask_altered(altered);
            }
        }
    }

    /// The bricks of the box, once, with what each grid is to visit of them.
    fn plan_together<E>(
        &mut self,
        lo: IVec3,
        hi: IVec3,
        (masked, coloured): (bool, bool),
        edit: &E,
    ) -> Vec<Planned>
    where
        E: Brings<Brick> + Brings<MaskBrick> + Brings<PaintBrick>,
    {
        // The field's keeps its own answer then, as its other edits do: what
        // the tests hold a skip to asks for every brick besides.
        let every = super::shortcuts_off();
        let mut plan = std::mem::take(&mut self.scratch.plan);
        let mut planned = Vec::new();
        let layers = if coloured { self.layer_fields() } else { Vec::new() };
        let protection = |coord| self.mask.protection_fill(coord);
        plan.make(
            lo,
            hi,
            None,
            |coord| self.brick_fill(coord),
            protection,
            |preview| {
                let &BrickPreview { coord, lo, hi, mask, .. } = preview;
                let verdict = Brings::<Brick>::verdict(edit, 0, preview);
                let field = verdict.within(lo, hi);
                let mask = masked.then_some(BrickPreview { coord, lo, hi, uniform: mask, mask });
                let mask = mask.and_then(|preview| match every {
                    true => Some((lo, hi)),
                    false => Brings::<MaskBrick>::verdict(edit, 0, &preview).within(lo, hi),
                });
                // Where the field can hold paint, or may once it is written.
                let mut paint = Vec::new();
                if coloured && (field.is_some() || self.brick(coord).is_some_and(can_hold_paint)) {
                    paint.extend(layers.iter().enumerate().map(|(layer, held)| {
                        let uniform = held.brick_fill(coord);
                        let preview = BrickPreview { coord, lo, hi, uniform, mask: preview.mask };
                        match every {
                            true => Some((lo, hi)),
                            false => {
                                Brings::<PaintBrick>::verdict(edit, layer, &preview).within(lo, hi)
                            }
                        }
                    }));
                    if paint.iter().all(Option::is_none) {
                        paint.clear();
                    }
                }
                let one = Planned { coord, field, mask, paint };
                if !one.is_empty() {
                    planned.push(one);
                }
                verdict
            },
        );
        self.scratch.plan = plan;
        planned
    }
}

/// The voxels of a row of a brick from `from` to `to`, a bit each.
#[inline]
fn bits_of(from: i32, to: i32) -> u32 {
    (u32::MAX >> (BRICK_DIM as i32 - 1 - (to - from))) << from
}

/// Write one brick of every grid.
fn write_together<E>(edit: &E, work: &mut Work, voxel_size: f32, inverted: bool)
where
    E: Brings<Brick> + Brings<MaskBrick> + Brings<PaintBrick>,
{
    let coord = work.coord;
    let mut brick = E::Brick::default();
    let mut field = Side::of(edit, &mut brick, coord, &mut work.field);
    let mut mask = work.mask.as_mut().map(|taken| Side::of(edit, &mut brick, coord, taken));
    let mut paint: Vec<_> =
        work.paint.iter_mut().map(|taken| Side::of(edit, &mut brick, coord, taken)).collect();
    drop(brick);

    let origin = coord.origin();
    let dim = BRICK_DIM as i32;
    for (z, y) in (0..dim).flat_map(|z| (0..dim).map(move |y| (z, y))) {
        let start = origin + IVec3::new(0, y, z);
        let row = brick_index(0, y as usize, z as usize);
        let mut any = field.begin(origin, start, row);
        if let Some(mask) = &mut mask {
            any |= mask.begin(origin, start, row);
        }
        for layer in &mut paint {
            any |= layer.begin(origin, start, row);
        }
        if any == 0 {
            continue;
        }
        if field.wanted == 0 && !paint.is_empty() {
            // For what of it can hold paint.
            field.read(row);
        }
        let mut rest = any;
        while rest != 0 {
            let x = rest.trailing_zeros() as usize;
            rest &= rest - 1;
            let voxel = start.with_x(origin.x + x as i32);
            let Some(source) = edit.source(voxel, voxel.as_vec3() * voxel_size) else {
                continue;
            };
            if field.wanted >> x & 1 != 0 {
                let value = Brings::<Brick>::brought(edit, 0, voxel, source);
                field.put(x, value.clamp(INSIDE, OUTSIDE));
            }
            if let Some(mask) = &mut mask
                && mask.wanted >> x & 1 != 0
            {
                let protection = Brings::<MaskBrick>::brought(edit, 0, voxel, source);
                mask.put(x, resolved(protection, inverted));
            }
            for layer in &mut paint {
                if layer.wanted >> x & 1 != 0 && PaintField::paintable(field.values[x]) {
                    let rgba = Brings::<PaintBrick>::brought(edit, layer.layer, voxel, source);
                    layer.put(x, stored(rgba));
                }
            }
        }
        field.end(start, row);
        if let Some(mask) = &mut mask {
            mask.end(start, row);
        }
        for layer in &mut paint {
            layer.end(start, row);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::field::Rgba;
    use crate::testing::same_grids;

    const RED: Rgba = [200, 30, 20, 255];

    /// Raises the field by 0.7, protects by 200 and paints red, and leaves of
    /// each grid the bricks it is told to and, of the rest, a third of the
    /// rows, not the same ones in any two of them.
    ///
    /// It says of the rows that they are as they would be, which they are not,
    /// so that a voxel written which was to be left is one that shows.
    struct Lay {
        before: Volume,
        /// Whether the field, the mask and the paint are visited at all.
        visits: [bool; 3],
    }

    impl Lay {
        fn verdict_of(&self, grid: usize) -> BrickVerdict {
            if self.visits[grid] { BrickVerdict::Whole } else { BrickVerdict::Skip }
        }

        /// Whether the row that `voxel` is in is visited in this grid.
        fn row(&self, grid: usize, voxel: IVec3) -> bool {
            self.visits[grid] && (voxel.y + voxel.z).rem_euclid(3) != grid as i32
        }

        fn leave_of(&self, grid: usize, coord: BrickCoord, lines: &mut Bits) {
            for (row, line) in lines.iter_mut().enumerate() {
                let (y, z) = ((row % BRICK_DIM) as i32, (row / BRICK_DIM) as i32);
                if !self.row(grid, coord.origin() + IVec3::new(0, y, z)) {
                    *line = u32::MAX;
                }
            }
        }
    }

    impl Warps for Lay {
        type Source = IVec3;
        type Brick = ();

        fn source(&self, voxel: IVec3, _: Vec3) -> Option<IVec3> {
            Some(voxel)
        }
    }

    macro_rules! brings {
        ($brick:ty, $value:ty, $grid:literal, |$lay:ident, $voxel:ident| $brought:expr) => {
            impl Brings<$brick> for Lay {
                fn verdict(&self, _: usize, _: &BrickPreview<$value>) -> BrickVerdict {
                    self.verdict_of($grid)
                }

                fn leave(
                    &self,
                    _: usize,
                    _: &mut (),
                    coord: BrickCoord,
                    _: Held<'_, $value>,
                    lines: &mut Bits,
                ) {
                    self.leave_of($grid, coord, lines);
                }

                fn brought(&self, _: usize, _: IVec3, $voxel: IVec3) -> $value {
                    let $lay = self;
                    $brought
                }
            }
        };
    }
    brings!(Brick, f32, 0, |lay, voxel| lay.before.sample_voxel(voxel) + 0.7);
    brings!(MaskBrick, u8, 1, |_lay, _voxel| 200);
    brings!(PaintBrick, Rgba, 2, |_lay, _voxel| RED);

    /// Whichever of the three visit a brick, and whichever rows of it, one pass
    /// leaves what a pass for each leaves, marks what they mark, and is undone
    /// whole. Above all: paint goes by the field of its own voxel where the
    /// field is not visited itself, in a row or in a whole brick.
    #[test]
    fn each_grid_is_written_where_it_asked_and_nowhere_else() {
        let mut start = Volume::new(1.0);
        start.seed_sphere(Vec3::splat(32.0), 14.0);
        start.take_dirty(&mut Vec::new());
        let (lo, hi) = (IVec3::splat(13), IVec3::splat(45));
        for which in 1..8 {
            let visits = [which & 1 != 0, which & 2 != 0, which & 4 != 0];
            let lay = Lay { before: start.duplicated(IVec3::ZERO), visits };
            let mut ways: [Volume; 2] = std::array::from_fn(|_| start.duplicated(IVec3::ZERO));
            for volume in &mut ways {
                volume.take_dirty(&mut Vec::new());
                volume.begin_stroke();
            }
            let [one, other] = &mut ways;
            one.edit_together(lo, hi, (true, true), &lay);
            other.edit_voxels(
                lo,
                hi,
                |voxel, _, held| {
                    if lay.row(0, voxel) { held + 0.7 } else { held }
                },
            );
            other.edit_mask(lo, hi, |voxel, _, held| if lay.row(1, voxel) { 200 } else { held });
            other.edit_paint(
                lo,
                hi,
                |voxel, _, held, _| if lay.row(2, voxel) { RED } else { held },
            );

            assert_eq!(same_grids(one, other), Ok(()), "visiting {visits:?}");
            let marks = |volume: &mut Volume| {
                let mut marks = Vec::new();
                volume.take_dirty(&mut marks);
                marks.sort_unstable_by_key(|coord: &BrickCoord| coord.0.to_array());
                marks
            };
            assert_eq!(marks(one), marks(other), "the marks, visiting {visits:?}");
            for volume in ways.iter_mut() {
                let edit = volume.end_stroke().expect("something changed");
                volume.apply_edit(edit);
                assert_eq!(same_grids(volume, &start), Ok(()), "undone, visiting {visits:?}");
            }
        }
    }

    #[test]
    fn a_row_has_a_bit_for_each_voxel_from_one_to_the_other() {
        assert_eq!(bits_of(0, 31), u32::MAX);
        assert_eq!(bits_of(0, 0), 1);
        assert_eq!(bits_of(31, 31), 1 << 31);
        assert_eq!(bits_of(3, 5), 0b11_1000);
    }
}
