// SPDX-License-Identifier: AGPL-3.0-only

//! What a shape being dragged out looks like before it is set down: a
//! coarse mesh of it, drawn over the model, and not the shape joined into
//! the field at every move.
//!
//! The maintainer asked whether a gesture could be tried against something
//! coarser and applied to the real thing. For an insert it can: a move of
//! the drag used to put the body back as it was and join the shape again,
//! fifty milliseconds a move for a ball 80 voxels across, measured by
//! `what_a_move_of_an_insert_costs` in release on the build machine, and
//! then the meshing of every brick it touched. Now a move samples the
//! shape's own distance on a grid of [`CELLS`] a side and meshes that,
//! which is a few thousand samples, and the join is done once, when the
//! button comes up. What the preview does not show is the soft join to
//! the body, which only the real join makes.
//!
//! A cable's tube is not drawn on that grid but swept along its centre
//! line ([`tube_mesh`]), a ring of [`SIDES`] corners at each of its points.
//! The grid's cells are a fortieth of the longest side of the box the
//! cable is in, so a cable thinner than about two of them (a millimetre
//! thick along a path ten centimetres long) fell between the samples and
//! was not drawn, and a cable whose box is a cube cost the grid's 74,000
//! samples times its runs (arithmetic: 42 cubed, and a run of a laid
//! cable is 0.6 of its radius). Its ends, a collar, a ball or a flange,
//! are small and are drawn on the grid. Issue 571.

use glam::{IVec3, Quat, Vec3};
use hani_core::solid::Solid;

/// How many cells the preview's grid is across its longest side.
pub(super) const CELLS: usize = 40;

/// A coarse mesh of the union of `solids`, as triangles: surface nets on a
/// grid over the box that holds them.
pub(super) fn coarse_mesh(solids: &[&dyn Solid]) -> Vec<[Vec3; 3]> {
    let Some((low, high)) =
        solids.iter().map(|solid| solid.bounds()).reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
    else {
        return Vec::new();
    };
    let span = (high - low).max_element();
    if !(span.is_finite() && span > 0.0) {
        return Vec::new();
    }
    let step = span / CELLS as f32;
    let low = low - Vec3::splat(step);
    let counts = (((high - low) / step).ceil().as_ivec3() + IVec3::splat(2)).max(IVec3::ONE);
    let (nx, ny, nz) = (counts.x as usize, counts.y as usize, counts.z as usize);
    let at = |x: usize, y: usize, z: usize| low + Vec3::new(x as f32, y as f32, z as f32) * step;
    let index = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;
    let mut values = vec![0.0_f32; nx * ny * nz];
    for z in 0..nz {
        for y in 0..ny {
            for x in 0..nx {
                let point = at(x, y, z);
                values[index(x, y, z)] =
                    solids.iter().map(|solid| solid.distance(point)).fold(f32::MAX, f32::min);
            }
        }
    }
    let inside = |x: usize, y: usize, z: usize| values[index(x, y, z)] < 0.0;

    // A vertex in each cell the surface passes through: the mean of where
    // it crosses the cell's edges.
    let mut vertex: Vec<Option<Vec3>> = vec![None; nx * ny * nz];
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
    for z in 0..nz - 1 {
        for y in 0..ny - 1 {
            for x in 0..nx - 1 {
                let mut sum = Vec3::ZERO;
                let mut crossings = 0;
                for (a, b) in EDGES {
                    let (pa, pb) = ((x + a[0], y + a[1], z + a[2]), (x + b[0], y + b[1], z + b[2]));
                    let (va, vb) =
                        (values[index(pa.0, pa.1, pa.2)], values[index(pb.0, pb.1, pb.2)]);
                    if (va < 0.0) != (vb < 0.0) {
                        let t = (va / (va - vb)).clamp(0.0, 1.0);
                        sum += at(pa.0, pa.1, pa.2).lerp(at(pb.0, pb.1, pb.2), t);
                        crossings += 1;
                    }
                }
                if crossings > 0 {
                    vertex[index(x, y, z)] = Some(sum / crossings as f32);
                }
            }
        }
    }

    // A quad across each grid edge the surface crosses, between the four
    // cells round it.
    let mut triangles = Vec::new();
    let mut quad = |cells: [(usize, usize, usize); 4]| {
        let corners: Option<Vec<Vec3>> =
            cells.iter().map(|(x, y, z)| vertex[index(*x, *y, *z)]).collect();
        if let Some(c) = corners {
            triangles.push([c[0], c[1], c[2]]);
            triangles.push([c[0], c[2], c[3]]);
        }
    };
    for z in 1..nz - 1 {
        for y in 1..ny - 1 {
            for x in 1..nx - 1 {
                let here = inside(x, y, z);
                if x + 1 < nx && here != inside(x + 1, y, z) {
                    quad([(x, y - 1, z - 1), (x, y, z - 1), (x, y, z), (x, y - 1, z)]);
                }
                if y + 1 < ny && here != inside(x, y + 1, z) {
                    quad([(x - 1, y, z - 1), (x, y, z - 1), (x, y, z), (x - 1, y, z)]);
                }
                if z + 1 < nz && here != inside(x, y, z + 1) {
                    quad([(x - 1, y - 1, z), (x, y - 1, z), (x, y, z), (x - 1, y, z)]);
                }
            }
        }
    }
    triangles
}

/// How many corners a ring of a tube's preview has.
pub(super) const SIDES: usize = 16;

/// The most a tube's direction turns between two of its rings at a corner,
/// in radians: about twenty degrees. A corner that turns less has one ring,
/// facing half way between the two runs.
const MOST_TURN: f32 = 0.35;

/// How many rings a round end of a tube has, the end's own point after.
const CAP_RINGS: usize = 3;

/// A mesh of the tube of `radius` round the path through `points`, as
/// triangles, which is what a cable of steps (`hani_core::solid::Step`)
/// between those points is: round at each end, and closed from the last
/// point back to the first when `closed`.
///
/// Every corner is `radius` from a point of the path: a ring round each
/// point, square to the path, and at a corner that turns further than
/// [`MOST_TURN`], rings round the corner's point turning from the one run
/// to the next, which is the ball the steps' round ends make there. So no
/// corner is outside the cable, and where the path does not come back near
/// itself every corner is on its surface. The rings are carried from one
/// to the next without turning about the path, so that the sides do not
/// twist; a closed tube's twist round the loop is spread over its rings.
///
/// Points nearer together than a hundredth of the radius are one. A path
/// of one point is a ball.
pub(super) fn tube_mesh(points: &[Vec3], radius: f32, closed: bool) -> Vec<[Vec3; 3]> {
    if !(radius.is_finite() && radius > 0.0) {
        return Vec::new();
    }
    let near = radius * 0.01;
    let mut path: Vec<Vec3> = Vec::with_capacity(points.len());
    for &point in points.iter().filter(|point| point.is_finite()) {
        if path.last().is_none_or(|last| last.distance(point) > near) {
            path.push(point);
        }
    }
    while closed && path.len() > 1 && path[path.len() - 1].distance(path[0]) <= near {
        path.pop();
    }
    let closed = closed && path.len() > 2;
    let Some(&first) = path.first() else {
        return Vec::new();
    };
    // The rings, each a centre and the way the path goes through it.
    let mut rings: Vec<(Vec3, Vec3)> = Vec::new();
    if path.len() == 1 {
        rings.push((first, Vec3::X));
    } else {
        let count = path.len();
        let runs = if closed { count } else { count - 1 };
        let along: Vec<Vec3> =
            (0..runs).map(|run| (path[(run + 1) % count] - path[run]).normalize()).collect();
        for (index, &point) in path.iter().enumerate() {
            let before = if index > 0 {
                Some(along[index - 1])
            } else if closed {
                Some(along[runs - 1])
            } else {
                None
            };
            let after = along.get(index).copied();
            match (before, after) {
                (Some(before), Some(after)) => corner(&mut rings, point, before, after),
                (Some(only), None) | (None, Some(only)) => rings.push((point, only)),
                (None, None) => {}
            }
        }
    }
    // Each ring's first corner points this way: carried along the path.
    let mut sides: Vec<Vec3> = Vec::with_capacity(rings.len());
    let mut side = rings[0].1.any_orthonormal_vector();
    for (index, &(_, through)) in rings.iter().enumerate() {
        if index > 0 {
            side = Quat::from_rotation_arc(rings[index - 1].1, through) * side;
        }
        side = (side - through * side.dot(through)).normalize_or(through.any_orthonormal_vector());
        sides.push(side);
    }
    if closed {
        // Round the loop and back to the first ring, the side has turned
        // about the path by the loop's twist: spread back over the rings.
        let (_, through) = rings[0];
        let last = rings[rings.len() - 1].1;
        let home = Quat::from_rotation_arc(last, through) * sides[sides.len() - 1];
        let twist = through.cross(sides[0]).dot(home).atan2(sides[0].dot(home));
        let count = rings.len() as f32;
        for (index, side) in sides.iter_mut().enumerate() {
            let back = Quat::from_axis_angle(rings[index].1, -twist * index as f32 / count);
            *side = back * *side;
        }
    }
    let corners = |centre: Vec3, through: Vec3, side: Vec3, wide: f32| -> [Vec3; SIDES] {
        let up = through.cross(side);
        std::array::from_fn(|corner| {
            let angle = std::f32::consts::TAU * corner as f32 / SIDES as f32;
            centre + (side * angle.cos() + up * angle.sin()) * wide
        })
    };
    let made: Vec<[Vec3; SIDES]> = rings
        .iter()
        .zip(&sides)
        .map(|(&(centre, through), &side)| corners(centre, through, side, radius))
        .collect();
    let mut triangles = Vec::new();
    let band = |triangles: &mut Vec<[Vec3; 3]>, from: &[Vec3; SIDES], to: &[Vec3; SIDES]| {
        for corner in 0..SIDES {
            let next = (corner + 1) % SIDES;
            triangles.push([from[corner], from[next], to[next]]);
            triangles.push([from[corner], to[next], to[corner]]);
        }
    };
    for pair in made.windows(2) {
        band(&mut triangles, &pair[0], &pair[1]);
    }
    if closed {
        band(&mut triangles, &made[made.len() - 1], &made[0]);
        return triangles;
    }
    // A round end at each end, the start's facing back along the path.
    let ends = [(0, -1.0), (made.len() - 1, 1.0)];
    for (ring, facing) in ends {
        let (centre, through) = rings[ring];
        let out = through * facing;
        let mut last = made[ring];
        for step in 1..=CAP_RINGS {
            let angle = std::f32::consts::FRAC_PI_2 * step as f32 / (CAP_RINGS + 1) as f32;
            let next = corners(
                centre + out * (radius * angle.sin()),
                through,
                sides[ring],
                radius * angle.cos(),
            );
            band(&mut triangles, &last, &next);
            last = next;
        }
        let tip = centre + out * radius;
        for corner in 0..SIDES {
            triangles.push([last[corner], last[(corner + 1) % SIDES], tip]);
        }
    }
    triangles
}

/// The rings round a corner of a tube at `at`, where the path comes in
/// along `before` and goes on along `after`: one facing half way when it
/// turns by no more than [`MOST_TURN`], and otherwise rings that turn from
/// the one to the other by at most that.
fn corner(rings: &mut Vec<(Vec3, Vec3)>, at: Vec3, before: Vec3, after: Vec3) {
    let turn = before.angle_between(after);
    if turn.is_nan() || turn <= MOST_TURN {
        rings.push((at, (before + after).normalize_or(after)));
        return;
    }
    let whole = Quat::from_rotation_arc(before, after);
    let steps = (turn / MOST_TURN).ceil() as usize;
    for step in 0..=steps {
        let share = step as f32 / steps as f32;
        rings.push((at, (Quat::IDENTITY.slerp(whole, share) * before).normalize()));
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
        assert!(tube_mesh(&[], 1.0, false).is_empty());
    }

    /// How far `point` is from the path through `points`.
    fn off_the_path(points: &[Vec3], closed: bool, point: Vec3) -> f32 {
        let step = |from: Vec3, to: Vec3| {
            let run = to - from;
            let along = ((point - from).dot(run) / run.length_squared().max(f32::MIN_POSITIVE))
                .clamp(0.0, 1.0);
            point.distance(from + run * along)
        };
        let mut nearest = points.iter().map(|at| at.distance(point)).fold(f32::MAX, f32::min);
        for pair in points.windows(2) {
            nearest = nearest.min(step(pair[0], pair[1]));
        }
        if closed && let (Some(&first), Some(&last)) = (points.first(), points.last()) {
            nearest = nearest.min(step(last, first));
        }
        nearest
    }

    /// Every edge of `triangles` is an edge of exactly two of them: the
    /// mesh is a closed shell, with no hole where a corner, an end or the
    /// seam of a loop meets the rest. Corners are compared bit for bit:
    /// each is made once and copied into every triangle it is a corner of.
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
        edges.values().all(|count| *count == 2)
    }

    /// **A tube's preview is the cable**: an open path with a right-angled
    /// corner, and a closed loop, at a radius of 1.5. No corner of any
    /// triangle is further from the path than the radius, and three in
    /// four of them are the radius from it to a fiftieth of it. A ring
    /// stands square to the turn at its point, so its inner side dips
    /// into the cable by up to the radius times 1 - cos(`MOST_TURN` / 2),
    /// 0.015; the inner half of each ring turning a sharp corner is
    /// nearer the next run, deeper inside. And each is a closed shell.
    #[test]
    fn a_tubes_preview_lies_on_the_cable_round_its_path() {
        let radius = 1.5;
        let bent = [Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), Vec3::new(10.0, 10.0, 0.0)];
        let ring: Vec<Vec3> = (0..24)
            .map(|step| {
                let angle = std::f32::consts::TAU * step as f32 / 24.0;
                Vec3::new(angle.cos(), 0.3 * angle.sin(), angle.sin()) * 12.0
            })
            .collect();
        for (case, points, closed) in [("bent", &bent[..], false), ("loop", &ring[..], true)] {
            let triangles = tube_mesh(points, radius, closed);
            assert!(closed_shell(&triangles), "{case}: not a closed shell");
            let mut on = 0;
            let corners = triangles.len() * 3;
            for corner in triangles.iter().flatten() {
                let off = off_the_path(points, closed, *corner);
                assert!(off <= radius * 1.0001, "{case}: {corner} is {off} from the path");
                if (off - radius).abs() <= radius * 0.02 {
                    on += 1;
                }
            }
            assert!(on * 4 >= corners * 3, "{case}: only {on} of {corners} on the cable");
        }
    }

    /// How far along the ray from `from` along `way` (a unit vector) it
    /// first meets one of `triangles`, if it does. A triangle reaches
    /// `EDGE` of its sides past them: a ray through the edge of two is
    /// otherwise put just outside of each by rounding, and which rays are
    /// so differs from one system's cosine to the next (issue 779).
    fn first_hit(triangles: &[[Vec3; 3]], from: Vec3, way: Vec3) -> Option<f32> {
        const EDGE: f32 = 1.0e-5;
        let mut nearest: Option<f32> = None;
        for &[a, b, c] in triangles {
            let (ab, ac) = (b - a, c - a);
            let p = way.cross(ac);
            let det = ab.dot(p);
            if det.abs() < 1.0e-9 {
                continue;
            }
            let to = from - a;
            let u = to.dot(p) / det;
            let q = to.cross(ab);
            let v = way.dot(q) / det;
            let t = ac.dot(q) / det;
            if u >= -EDGE && v >= -EDGE && u + v <= 1.0 + EDGE && t > 0.0 {
                nearest = Some(nearest.map_or(t, |n| n.min(t)));
            }
        }
        nearest
    }

    /// **A sharp corner of a tube is round on its outside**, as the round
    /// ends of the steps meeting there make it: a path that turns a right
    /// angle, and every way out of the corner's point over the outside of
    /// the turn, a tenth of a degree apart in its plane and tilted out of
    /// it, meets the tube the radius away, to a twentieth of it. The rings
    /// round the corner turn by at most `MOST_TURN`, so a band between two
    /// sags inside by the radius times 1 - cos(`MOST_TURN` / 2), 0.015, and
    /// a side of a ring of 16 by 1 - cos(pi / 16), 0.019: 0.034 at most,
    /// together.
    #[test]
    fn a_sharp_corner_of_a_tube_is_round_outside() {
        let radius = 1.5;
        let at = Vec3::new(10.0, 0.0, 0.0);
        let bent = [Vec3::ZERO, at, Vec3::new(10.0, 10.0, 0.0)];
        let triangles = tube_mesh(&bent, radius, false);
        for round in 0..=900 {
            let turned = std::f32::consts::FRAC_PI_2 * round as f32 / 900.0;
            for tilt in [-60.0_f32, -30.0, 0.0, 30.0, 60.0] {
                let tilt = tilt.to_radians();
                let way =
                    Vec3::new(turned.cos(), -turned.sin(), 0.0) * tilt.cos() + Vec3::Z * tilt.sin();
                let hit = first_hit(&triangles, at, way);
                assert!(
                    hit.is_some_and(|far| far <= radius * 1.0001 && far >= radius * 0.95),
                    "out of the corner along {way}, the tube is met at {hit:?}, not {radius}"
                );
            }
        }
    }

    /// One point, or several in one place, is a ball of the radius.
    #[test]
    fn a_tube_of_one_point_is_a_ball() {
        let at = Vec3::new(1.0, 2.0, 3.0);
        for points in [vec![at], vec![at, at + Vec3::splat(1.0e-4)]] {
            let triangles = tube_mesh(&points, 2.0, false);
            assert!(closed_shell(&triangles), "not a closed shell");
            for corner in triangles.iter().flatten() {
                assert!((corner.distance(at) - 2.0).abs() < 1.0e-3, "{corner} is off the ball");
            }
        }
    }

    use hani_core::testing::float_in;

    proptest::proptest! {
        /// For any path, open or closed, at any radius: no corner of the
        /// preview is further from the path than the radius.
        #[test]
        fn no_corner_of_a_tube_is_outside_the_cable(
            points in proptest::collection::vec(
                (float_in(-20.0..20.0), float_in(-20.0..20.0), float_in(-20.0..20.0)), 1..12),
            radius in float_in(0.1..5.0),
            closed: bool,
        ) {
            let points: Vec<Vec3> = points.into_iter().map(Vec3::from).collect();
            let triangles = tube_mesh(&points, radius, closed);
            proptest::prop_assert!(!triangles.is_empty());
            for corner in triangles.iter().flatten() {
                let off = off_the_path(&points, closed, *corner);
                proptest::prop_assert!(off <= radius * 1.001 + 1.0e-4, "{} is {} off", corner, off);
            }
        }
    }
}
