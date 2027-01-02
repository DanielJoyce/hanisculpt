// SPDX-License-Identifier: AGPL-3.0-only

//! What a shape being dragged out looks like before it is set down: a
//! coarse mesh of it, drawn over the model, and not the shape joined into
//! the field at every move.
//!
//! The maintainer asked whether a gesture could be tried against something
//! coarser and applied to the real thing. For an insert it can: a move of
//! the drag used to put the body back as it was and join the shape again,
//! fifty milliseconds a move for a ball 80 voxels across, measured in
//! release on the build machine (the join is `join/shape` of
//! `benches/operations.rs` in the core), and then the meshing of every brick it touched. Now a move samples the
//! shape's own distance on a grid and meshes that, and the join is done
//! once, when the button comes up.
//!
//! **The grid is only where the surface is** ([`surface_of`]): in blocks of
//! [`BLOCK`] cells, and a block whose middle is further from every solid
//! than the block reaches is never made. So its cells can be as small as
//! the shape needs: a [`CELLS`]th of the box of a shape, and of a cable a
//! share of its own radius ([`cable_cell`]) however long it is.
//!
//! A cable was first drawn as a tube swept along its centre line (issue
//! 571). A sweep folds through itself where the path turns tighter than the
//! radius or crosses itself or its mirror, and it cannot show a join (issue
//! 592). This is the surface of the cable's distance, the nearest of the
//! very pieces Apply joins, so it has no inside to show; and with [`Onto`]
//! that distance is eased into the body's by the join's own formula, and
//! what lies inside the body is left out.

use glam::{IVec3, Vec3};
use hani_core::solid::{self, STEEPEST, Solid, Step};
use hani_core::{Flip, Volume};
use rayon::prelude::*;

/// How many cells the preview's grid is across the longest side of a shape.
pub(super) const CELLS: usize = 40;

/// How many cells a block of the grid is across.
const BLOCK: i32 = 8;

/// Corners along a side of what a block reads: its own cells' and one cell
/// before them, whose vertices its first quads need.
const SIDE: usize = BLOCK as usize + 2;

/// The most runs of a cable drawn as one.
const MOST_MERGED: usize = 16;

/// How many times, at the most, a vertex is moved nearer the surface.
const PUTS: usize = 5;

/// How near the surface is near enough for a vertex, in cells.
const NEAR_ENOUGH: f32 = 0.08;

/// How many cells the surface of all of a cable is drawn with, at the most
/// that [`cable_cell`] can hold it to.
const CABLE_CELLS: f32 = 15_000.0;

/// The widest a cell is, in a cable's radii, that still draws it whole.
const WIDEST_CELL: f32 = 0.75;

/// A body the shape is drawn as joined to, and how softly.
#[derive(Clone, Copy)]
pub(super) struct Onto<'a> {
    pub body: &'a Volume,
    /// How wide the join is, in the body's voxels.
    pub blend: f32,
}

/// How many cells the surface of a cable and all its copies may take before
/// one is meshed and the others are drawn from it.
const MOST_CELLS: f32 = 2.0 * CABLE_CELLS;

/// Whether a cable of `radius`, `length` of it in all with its copies, is too
/// much to mesh each copy where it is: a thin one with radial copies took
/// tenths of a second a move, and seconds on one thread (issue 592).
pub(super) fn too_many_copies(radius: f32, length: f32) -> bool {
    let cell = cable_cell(radius, length);
    std::f32::consts::TAU * radius * length / (cell * cell) > MOST_CELLS
}

/// How many cells one cable and the copies carried from it are drawn with
/// together, at the most that [`carried_cell`] can hold them to: some
/// 1.1 million triangles.
const CARRIED_CELLS: f32 = 400_000.0;

/// The most triangles that are drawn of a cable and the copies carried from
/// it. The renderer's buffer holds three million on the devices with the
/// least (`hani_gpu`'s overlay), and other things are drawn from it too.
pub(super) const MOST_CARRIED: usize = 2_000_000;

/// How big a cell one cable is drawn with that the copies are carried from:
/// what [`cable_cell`] says of its own `length`, or more where `all` of it,
/// the copies with it, is long.
pub(super) fn carried_cell(radius: f32, length: f32, all: f32) -> f32 {
    let area = std::f32::consts::TAU * radius * all;
    let together = (area / CARRIED_CELLS).sqrt().min(radius * WIDEST_CELL);
    cable_cell(radius, length).max(together)
}

/// `mesh`, and after it each of its copies by `flips`, as the solids'
/// mirrors are (`solid::with_solids`), as many of them as make
/// [`MOST_CARRIED`] triangles. A cable is drawn no coarser than shows it
/// whole, so the most copies of the longest are not all drawn.
#[contracts::debug_ensures(ret.len() <= MOST_CARRIED.max(old(mesh.len())))]
pub(super) fn copied(mesh: Vec<[Vec3; 3]>, flips: &[Flip]) -> Vec<[Vec3; 3]> {
    let room = (MOST_CARRIED / mesh.len().max(1)).saturating_sub(1);
    let flips = &flips[..flips.len().min(room)];
    let each = |flip: &Flip| {
        let flip = *flip;
        mesh.par_iter().map(move |triangle| triangle.map(|corner| flip.point(corner)))
    };
    let mut all = mesh.clone();
    all.reserve(mesh.len() * flips.len());
    for flip in flips {
        all.par_extend(each(flip));
    }
    all
}

/// How big a cell a cable of `radius` is drawn with, `length` of it in all
/// with its mirrors: a quarter of the radius, and for a very long one more,
/// up to three quarters of it, which still draws it whole.
pub(super) fn cable_cell(radius: f32, length: f32) -> f32 {
    let area = std::f32::consts::TAU * radius * length;
    (area / CABLE_CELLS).sqrt().clamp(radius * 0.25, radius * WIDEST_CELL)
}

/// `points` with those left out that a straight run passes within `off` of:
/// a line as it was drawn is a thousand short runs, most of them all but
/// straight on. The first run and the last stay as they are, for the ends
/// of the cable face along them.
pub(super) fn straightened(points: &[Vec3], off: f32) -> Vec<Vec3> {
    let count = points.len();
    if count < 5 {
        return points.to_vec();
    }
    let passes = |from: usize, to: usize| {
        let run = Step { from: points[from], to: points[to], radius: off };
        points[from + 1..to].iter().all(|point| run.distance(*point) <= 0.0)
    };
    let mut kept = vec![points[0], points[1]];
    let mut from = 1;
    while from < count - 2 {
        let mut to = from + 1;
        while to < count - 2 && to - from < MOST_MERGED && passes(from, to + 1) {
            to += 1;
        }
        kept.push(points[to]);
        from = to;
    }
    kept.push(points[count - 1]);
    kept
}

/// A coarse mesh of the union of `solids`, a [`CELLS`]th of their box to a
/// cell.
pub(super) fn coarse_mesh(solids: &[&dyn Solid]) -> Vec<[Vec3; 3]> {
    let Some((low, high)) =
        solids.iter().map(|solid| solid.bounds()).reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
    else {
        return Vec::new();
    };
    surface_of(solids, (high - low).max_element() / CELLS as f32, None)
}

/// The surface of the union of `solids` as triangles: surface nets on a
/// grid of `cell`. With `onto`, the surface they make joined softly to that
/// body, as far as it is outside the body: what is added to it.
pub(super) fn surface_of(
    solids: &[&dyn Solid],
    cell: f32,
    onto: Option<Onto<'_>>,
) -> Vec<[Vec3; 3]> {
    if !(cell.is_finite() && cell > 0.0) {
        return Vec::new();
    }
    let drawn = Drawn { solids, cell, onto };
    let blocks = drawn.blocks();
    let groups: Vec<&[(IVec3, u32)]> = blocks.chunk_by(|a, b| a.0 == b.0).collect();
    groups
        .par_iter()
        .map_init(|| onto.map(|onto| onto.body.sampler()), |body, near| drawn.block(near, body))
        .flatten_iter()
        .collect()
}

/// The body joined to, read by one thread.
type Body<'a> = Option<hani_core::Sampler<'a>>;

/// The solids being drawn, and the grid they are drawn on.
struct Drawn<'a> {
    solids: &'a [&'a dyn Solid],
    cell: f32,
    onto: Option<Onto<'a>>,
}

/// The corners of a cell, from its first, in a block's row of them.
const CORNERS: [usize; 8] = [
    0,
    1,
    SIDE,
    SIDE + 1,
    SIDE * SIDE,
    SIDE * SIDE + 1,
    SIDE * SIDE + SIDE,
    SIDE * SIDE + SIDE + 1,
];

/// The twelve edges of a cell.
const EDGES: [([usize; 3], [usize; 3]); 12] = [
    ([0, 0, 0], [1, 0, 0]),
    ([0, 1, 0], [1, 1, 0]),
    ([0, 0, 1], [1, 0, 1]),
    ([0, 1, 1], [1, 1, 1]),
    ([0, 0, 0], [0, 1, 0]),
    ([1, 0, 0], [1, 1, 0]),
    ([0, 0, 1], [0, 1, 1]),
    ([1, 0, 1], [1, 1, 1]),
    ([0, 0, 0], [0, 0, 1]),
    ([1, 0, 0], [1, 0, 1]),
    ([0, 1, 0], [0, 1, 1]),
    ([1, 1, 0], [1, 1, 1]),
];

/// Where a corner or a cell of a block's reading is in its row.
fn index(at: [usize; 3]) -> usize {
    (at[2] * SIDE + at[1]) * SIDE + at[0]
}

impl Drawn<'_> {
    /// How wide the join is, in world units.
    fn width(&self) -> f32 {
        self.onto.map_or(0.0, |onto| onto.blend.max(0.0) * onto.body.voxel_size())
    }

    /// How far from a solid a corner is worth asking about: the surface is
    /// within the join's width of the solids, and the corners of a cell it
    /// passes through are less than two cells further.
    fn reach(&self) -> f32 {
        self.width() + self.cell * 2.0
    }

    /// Each block within reach of a solid, with that solid, in the order of
    /// the blocks.
    fn blocks(&self) -> Vec<(IVec3, u32)> {
        let side = self.cell * BLOCK as f32;
        // A block reads a cell before its own and a corner after.
        let pad = Vec3::splat(self.reach() + self.cell);
        let mut near: Vec<(IVec3, u32)> = self
            .solids
            .par_iter()
            .enumerate()
            .flat_map_iter(|(which, solid)| {
                let mut found = Vec::new();
                let (low, high) = solid.bounds();
                if low.is_finite() && high.is_finite() {
                    let lo = ((low - pad) / side).floor().as_ivec3();
                    let hi = ((high + pad) / side).floor().as_ivec3();
                    self.blocks_of(*solid, lo, hi, &mut |block| found.push((block, which as u32)));
                }
                found
            })
            .collect();
        near.par_sort_unstable_by_key(|(block, which)| (block.z, block.y, block.x, *which));
        near
    }

    /// The blocks from `lo` to `hi` within reach of `solid`, by halves: a
    /// long run aslant is in few of the blocks of its box, and they are not
    /// all gone through to find it.
    fn blocks_of(&self, solid: &dyn Solid, lo: IVec3, hi: IVec3, found: &mut dyn FnMut(IVec3)) {
        let side = self.cell * BLOCK as f32;
        let span = hi - lo + IVec3::ONE;
        if solid.steady() {
            let middle = (lo.as_vec3() + span.as_vec3() * 0.5) * side;
            // From there to the furthest corner any of them reads.
            let half = (span.as_vec3() * 0.5 * side + self.cell).length();
            if solid.distance(middle) > half * STEEPEST + self.reach() {
                return;
            }
        }
        let axis = span.max_position();
        if span[axis] == 1 {
            found(lo);
            return;
        }
        let half = lo[axis] + span[axis] / 2;
        let (mut first, mut second) = (hi, lo);
        (first[axis], second[axis]) = (half - 1, half);
        self.blocks_of(solid, lo, first, found);
        self.blocks_of(solid, second, hi, found);
    }

    /// The distance `off` from the nearest of the solids at `point`, joined
    /// to the body, and the body's own, in world units. The body is read
    /// where it can matter: past the width the join changes nothing, and
    /// inside the solids it is inside whatever the body says.
    fn joined(&self, body: &mut Body<'_>, point: Vec3, off: f32) -> (f32, f32) {
        let (Some(onto), Some(body)) = (self.onto, body) else {
            return (off, f32::INFINITY);
        };
        let held = body.sample(point);
        let from_body = held * onto.body.voxel_size();
        // A field at the end of its band is at least that far, and no
        // distance: the join is a sixteenth of a voxel there at its widest.
        // Inside the body nothing is drawn, and the solid is left as it is.
        if held <= 0.0 || held >= hani_core::OUTSIDE * 0.99 || off >= self.width() {
            return (off, from_body);
        }
        (solid::nearer(off, from_body, self.width()), from_body)
    }

    /// The triangles of one block, `near` naming it and the solids near it.
    fn block(&self, near: &[(IVec3, u32)], body: &mut Body<'_>) -> Vec<[Vec3; 3]> {
        let Some(&(block, _)) = near.first() else {
            return Vec::new();
        };
        let reach = self.reach();
        let near: Vec<(&dyn Solid, Vec3, Vec3)> = near
            .iter()
            .map(|(_, which)| {
                let solid = self.solids[*which as usize];
                let (low, high) = solid.bounds();
                (solid, low - reach, high + reach)
            })
            .collect();
        let origin = block * BLOCK - IVec3::ONE;
        let at = |corner: [usize; 3]| {
            let corner = IVec3::new(corner[0] as i32, corner[1] as i32, corner[2] as i32);
            (origin + corner).as_vec3() * self.cell
        };
        // Each solid is asked of the corners in its own box and as far round
        // it as matters. A long cable is a thousand short runs, some twenty
        // of them near a block, and each is near few of its corners.
        let mut values = [f32::INFINITY; SIDE * SIDE * SIDE];
        for (solid, low, high) in &near {
            let last = Vec3::splat((SIDE - 1) as f32);
            let from = (*low / self.cell - origin.as_vec3()).ceil().max(Vec3::ZERO);
            let to = (*high / self.cell - origin.as_vec3()).floor().min(last);
            if from.cmpgt(to).any() {
                continue;
            }
            let (from, to) = (from.as_uvec3(), to.as_uvec3());
            let (first, last) = (from.x as usize, to.x as usize);
            for z in from.z as usize..=to.z as usize {
                for y in from.y as usize..=to.y as usize {
                    let mut corners = [Vec3::ZERO; SIDE];
                    for (x, corner) in corners.iter_mut().enumerate() {
                        *corner = at([x, y, z]);
                    }
                    let row = index([0, y, z]);
                    solid.lower(&corners[first..=last], &mut values[row + first..=row + last]);
                }
            }
        }
        if !values.iter().any(|value| *value < reach) {
            return Vec::new();
        }
        let width = self.width();
        // One for each corner inside.
        let mut within = [0_u8; SIDE * SIDE * SIDE];
        for z in 0..SIDE {
            for y in 0..SIDE {
                for x in 0..SIDE {
                    let value = &mut values[index([x, y, z])];
                    if *value > 0.0 && *value < width {
                        *value = self.joined(body, at([x, y, z]), *value).0;
                    }
                    within[index([x, y, z])] = u8::from(*value < 0.0);
                }
            }
        }
        if within.iter().all(|corner| *corner == within[0]) {
            return Vec::new();
        }
        let mut read = |point: Vec3| {
            let off = near
                .iter()
                .filter(|(_, low, high)| point.cmpge(*low).all() && point.cmple(*high).all())
                .map(|(solid, _, _)| solid.distance(point))
                .fold(f32::INFINITY, f32::min);
            self.joined(body, point, off)
        };
        // A vertex in each cell the surface passes through: the mean of where
        // it crosses the cell's edges, put on the surface along the way the
        // distance grows. With it whether it is outside the body.
        let mut vertex = [None::<(Vec3, bool)>; SIDE * SIDE * SIDE];
        for z in 0..SIDE - 1 {
            for y in 0..SIDE - 1 {
                for x in 0..SIDE - 1 {
                    let value = |c: [usize; 3]| values[index([x + c[0], y + c[1], z + c[2]])];
                    let cell = index([x, y, z]);
                    let inside: u8 = CORNERS.iter().map(|corner| within[cell + corner]).sum();
                    if inside == 0 || usize::from(inside) == CORNERS.len() {
                        continue;
                    }
                    let (mut sum, mut crossings) = (Vec3::ZERO, 0);
                    let mut uphill = Vec3::ZERO;
                    for (a, b) in EDGES {
                        let (va, vb) = (value(a), value(b));
                        uphill += (Vec3::from(b.map(|c| c as f32))
                            - Vec3::from(a.map(|c| c as f32)))
                            * (vb - va);
                        if (va < 0.0) != (vb < 0.0) {
                            let t = (va / (va - vb)).clamp(0.0, 1.0);
                            sum += at([x + a[0], y + a[1], z + a[2]])
                                .lerp(at([x + b[0], y + b[1], z + b[2]]), t);
                            crossings += 1;
                        }
                    }
                    let mut uphill = uphill.normalize_or_zero();
                    let mut put = sum / crossings as f32;
                    let mut shown = true;
                    // Once does on a smooth part. Where two meet the way up
                    // of the cell is neither's, and it is asked for.
                    for round in 0..PUTS {
                        let (off, from_body) = read(put);
                        shown = from_body > 0.0;
                        if !shown || off.abs() < self.cell * NEAR_ENOUGH {
                            break;
                        }
                        if round > 0 {
                            let by = self.cell * 0.02;
                            uphill = Vec3::from(
                                [Vec3::X, Vec3::Y, Vec3::Z]
                                    .map(|axis| read(put + axis * by).0 - off),
                            )
                            .normalize_or_zero();
                        }
                        put -= uphill * off.clamp(-self.cell * 0.5, self.cell * 0.5);
                    }
                    vertex[index([x, y, z])] = Some((put, shown));
                }
            }
        }
        // A quad across each edge of the block's own that the surface
        // crosses, between the four cells round it.
        let mut triangles = Vec::new();
        let mut quad = |cells: [[usize; 3]; 4]| {
            if let [Some(a), Some(b), Some(c), Some(d)] = cells.map(|cell| vertex[index(cell)])
                && (a.1 || b.1 || c.1 || d.1)
            {
                triangles.push([a.0, b.0, c.0]);
                triangles.push([a.0, c.0, d.0]);
            }
        };
        let inside = |corner: [usize; 3]| within[index(corner)];
        for z in 1..SIDE - 1 {
            for y in 1..SIDE - 1 {
                for x in 1..SIDE - 1 {
                    let here = inside([x, y, z]);
                    if here != inside([x + 1, y, z]) {
                        quad([[x, y - 1, z - 1], [x, y, z - 1], [x, y, z], [x, y - 1, z]]);
                    }
                    if here != inside([x, y + 1, z]) {
                        quad([[x - 1, y, z - 1], [x, y, z - 1], [x, y, z], [x - 1, y, z]]);
                    }
                    if here != inside([x, y, z + 1]) {
                        quad([[x - 1, y - 1, z], [x, y - 1, z], [x, y, z], [x - 1, y, z]]);
                    }
                }
            }
        }
        triangles
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hani_core::solid::{Form, Placed};

    /// A ball's preview is a closed shell about the ball: every corner of
    /// every triangle is within a cell of its surface, and it has enough of
    /// them to be a ball and not a box.
    #[test]
    fn a_balls_preview_lies_on_the_ball() {
        let ball = Placed::on(Form::Ball, Vec3::ZERO, Vec3::Y, Vec3::X, 10.0, 0.0).expect("a ball");
        let triangles = coarse_mesh(&[&ball]);
        assert!(triangles.len() > 1000, "only {} triangles", triangles.len());
        let cell = 20.0 / CELLS as f32;
        for corner in triangles.iter().flatten() {
            assert!(ball.distance(*corner).abs() < cell, "{corner} is off the ball");
        }
    }

    #[test]
    fn nothing_is_no_mesh() {
        assert!(coarse_mesh(&[]).is_empty());
        assert!(surface_of(&[], 1.0, None).is_empty());
    }

    /// The steps of a cable of `radius` through `points`.
    fn steps(points: &[Vec3], radius: f32, closed: bool) -> Vec<Step> {
        let step = |from: Vec3, to: Vec3| Step { from, to, radius };
        let mut steps: Vec<Step> = points.windows(2).map(|run| step(run[0], run[1])).collect();
        if closed && points.len() > 2 {
            steps.push(step(points[points.len() - 1], points[0]));
        }
        steps
    }

    fn drawn(steps: &[Step], cell: f32, onto: Option<Onto<'_>>) -> Vec<[Vec3; 3]> {
        let solids: Vec<&dyn Solid> = steps.iter().map(|step| step as &dyn Solid).collect();
        surface_of(&solids, cell, onto)
    }

    /// Every edge of `triangles` is an edge of two of them, or of four where
    /// two parts of the surface touch: a closed shell with no hole, over the
    /// seams of the blocks too. Corners are compared bit for bit.
    fn closed_shell(triangles: &[[Vec3; 3]]) -> bool {
        let key = |point: Vec3| point.to_array().map(f32::to_bits);
        let mut edges: std::collections::HashMap<([u32; 3], [u32; 3]), u32> =
            std::collections::HashMap::new();
        for triangle in triangles {
            for edge in 0..3 {
                let (a, b) = (key(triangle[edge]), key(triangle[(edge + 1) % 3]));
                *edges.entry(if a < b { (a, b) } else { (b, a) }).or_default() += 1;
            }
        }
        edges.values().all(|count| count % 2 == 0)
    }

    /// **A cable's preview is its surface, and nothing inside it** (issue
    /// 592): a right angle, a loop, a path that doubles back tighter than
    /// the radius, and one that crosses itself. Each a closed shell, and
    /// each corner of it on the surface to a twelfth of the radius, inside
    /// as well as outside: a tube swept along the path has corners the whole
    /// radius deep at a turn and at a crossing.
    #[test]
    fn a_cables_preview_has_nothing_inside_the_cable() {
        let radius = 1.5;
        let ring: Vec<Vec3> = (0..24)
            .map(|step| {
                let angle = std::f32::consts::TAU * step as f32 / 24.0;
                Vec3::new(angle.cos(), 0.3 * angle.sin(), angle.sin()) * 12.0
            })
            .collect();
        let bent = [Vec3::ZERO, Vec3::X * 10.0, Vec3::new(10.0, 10.0, 0.0)];
        let back = [Vec3::ZERO, Vec3::X * 10.0, Vec3::new(0.0, 1.0, 0.0)];
        let across =
            [Vec3::ZERO, Vec3::X * 10.0, Vec3::new(5.0, 6.0, 0.0), -Vec3::Y * 6.0 + Vec3::X * 5.0];
        for (case, points, closed) in [
            ("a right angle", &bent[..], false),
            ("a loop", &ring[..], true),
            ("back on itself", &back[..], false),
            ("over itself", &across[..], false),
        ] {
            let steps = steps(points, radius, closed);
            let triangles = drawn(&steps, cable_cell(radius, 40.0), None);
            assert!(triangles.len() > 500, "{case}: only {} triangles", triangles.len());
            assert!(closed_shell(&triangles), "{case}: not a closed shell");
            for corner in triangles.iter().flatten() {
                let off = steps.iter().map(|step| step.distance(*corner)).fold(f32::MAX, f32::min);
                assert!(off.abs() < radius / 12.0, "{case}: {corner} is {off} from the surface");
            }
        }
    }

    /// A long thin run aslant is found without going through its whole box,
    /// which here has eight million blocks.
    #[test]
    fn a_long_run_aslant_is_drawn_from_the_blocks_it_is_in() {
        let steps = steps(&[Vec3::ZERO, Vec3::splat(100.0)], 0.25, false);
        let solids: [&dyn Solid; 1] = [&steps[0]];
        let drawn = Drawn { solids: &solids, cell: 0.0625, onto: None };
        let asked = std::sync::atomic::AtomicUsize::new(0);
        struct Counted<'a>(&'a Step, &'a std::sync::atomic::AtomicUsize);
        impl Solid for Counted<'_> {
            fn distance(&self, point: Vec3) -> f32 {
                self.1.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                self.0.distance(point)
            }
            fn bounds(&self) -> (Vec3, Vec3) {
                self.0.bounds()
            }
            fn steady(&self) -> bool {
                true
            }
        }
        let counted = Counted(&steps[0], &asked);
        let counting: [&dyn Solid; 1] = [&counted];
        let found = Drawn { solids: &counting, ..drawn }.blocks();
        // And no more of them than it is near: without the halves passed over,
        // eight million blocks were found and nothing was asked.
        let blocks = found.len();
        assert!((200..20_000).contains(&blocks), "{blocks} blocks");
        let asked = asked.into_inner();
        assert!(asked < 100_000, "{asked} askings for {} blocks", found.len());
    }

    /// A line of many short runs is drawn from few, and none of its points
    /// is further from them than was asked; its first and last runs stay.
    #[test]
    fn a_line_all_but_straight_is_drawn_from_few_runs() {
        let points: Vec<Vec3> = (0..200)
            .map(|at| {
                let angle = at as f32 * 0.015;
                Vec3::new(angle.cos(), angle.sin(), 0.1 * angle) * 20.0
            })
            .collect();
        let few = straightened(&points, 0.05);
        assert!(few.len() < 60, "{} runs of 200", few.len());
        assert_eq!((few[0], few[1]), (points[0], points[1]));
        assert_eq!(few[few.len() - 2..], points[198..]);
        let runs = steps(&few, 0.0, false);
        for point in &points {
            let off = runs.iter().map(|run| run.distance(*point));
            assert!(off.fold(f32::MAX, f32::min) <= 0.0501, "{point} is off the line");
        }
    }

    /// **The soft join is drawn where the join puts it** (issue 592): a
    /// cable over a ball, joined over nothing, two voxels and the most there
    /// is. Every corner drawn is on the surface of the body the cable was
    /// really joined to, to half a voxel (in a crease the field, read between
    /// its voxels, is a third of one under), and some are where neither
    /// the cable nor the ball is alone, so the join is there.
    #[test]
    fn the_join_is_drawn_where_it_is_made() {
        let ball = Placed::on(Form::Ball, Vec3::ZERO, Vec3::Y, Vec3::X, 12.0, 0.0).expect("a ball");
        let body = solid::body(0.5, &[&ball]);
        let points =
            [Vec3::new(-9.0, 0.0, 13.0), Vec3::new(0.0, 0.0, 13.0), Vec3::new(3.0, 9.0, 11.0)];
        let steps = steps(&points, 2.0, false);
        let solids: Vec<&dyn Solid> = steps.iter().map(|step| step as &dyn Solid).collect();
        for blend in [0.0, 2.0, super::super::adding::BLEND_SPEC.most()] {
            let mut joined = body.duplicated(IVec3::ZERO);
            joined.begin_stroke();
            let mut join = solid::Join::new();
            join.begin();
            join.set(&mut joined, &solids, solid::How { cut: false, blend });
            let triangles = drawn(&steps, 0.4, Some(Onto { body: &body, blend }));
            // What is inside the body is not seen, and not drawn.
            for triangle in &triangles {
                let highest = triangle.map(|at| body.sample_world(at)).into_iter();
                let highest = highest.fold(f32::MIN, f32::max);
                assert!(highest > -0.5, "blend {blend}: {triangle:?} is inside the body");
            }
            let mut eased = 0;
            for corner in triangles.iter().flatten().filter(|at| body.sample_world(**at) > 0.0) {
                let off = joined.sample_world(*corner);
                assert!(off.abs() < 0.5, "blend {blend}: {corner} is {off} voxels off");
                let alone =
                    steps.iter().map(|step| step.distance(*corner)).fold(f32::MAX, f32::min);
                eased += usize::from(alone > 0.1 && body.sample_world(*corner) > 0.2);
            }
            assert_eq!(eased > 20, blend > 0.0, "blend {blend}: {eased} corners of a join");
        }
    }

    use hani_core::testing::float_in;

    proptest::proptest! {
        /// For any path, open or closed, at any radius: a closed shell, no
        /// corner of which is outside the cable by more than a cell's half
        /// or deeper in it than that.
        #[test]
        fn any_cable_is_drawn_whole_and_with_nothing_inside(
            points in proptest::collection::vec(
                (float_in(-20.0..20.0), float_in(-20.0..20.0), float_in(-20.0..20.0)), 2..7),
            radius in float_in(1.0..5.0),
            closed: bool,
        ) {
            let points: Vec<Vec3> = points.into_iter().map(Vec3::from).collect();
            let steps = steps(&points, radius, closed);
            let cell = cable_cell(radius, f32::MAX);
            let triangles = drawn(&steps, cell, None);
            proptest::prop_assert!(!triangles.is_empty());
            proptest::prop_assert!(closed_shell(&triangles));
            for corner in triangles.iter().flatten() {
                let off = steps.iter().map(|step| step.distance(*corner)).fold(f32::MAX, f32::min);
                proptest::prop_assert!(off.abs() <= cell * 0.5, "{} is {} off", corner, off);
            }
        }
    }
}
