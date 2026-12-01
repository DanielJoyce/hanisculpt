// SPDX-License-Identifier: AGPL-3.0-only

//! The reading of high ground wherever the surface falls on the voxel
//! lattice: round four of pull request 256 (issue 240).
//!
//! Every fixture of `high_ground_tests` and `high_ground_shapes_tests` has
//! its faces on voxel planes and its sides along the lattice's axes, and
//! the second review of the pull request moved them by a fraction of a
//! voxel and found bare stripes and notches inside the rims of tops that
//! read whole on the axes. Here the same tops are turned, tilted and
//! shifted by anything: a top is caught as it is on the axes, and what is
//! no top stays bare.

use glam::{IVec3, Mat3, Vec3};
use proptest::prelude::*;

use crate::Volume;
use crate::brick::{INSIDE, OUTSIDE};
use crate::paint::touch::{Drybrush, TOP_SHARE, ball_for, raised};

/// Half the plate's side and its depth, millimetres.
const HALF: f32 = 9.0;
const DEPTH: f32 = 5.0;

/// How tall each top stands, millimetres.
const TALL: f32 = 0.5;

/// How far in from a top's rim its interior begins, millimetres: nearer the
/// rim it is caught as an edge is.
const INSET: f32 = 0.3;

/// Where the plate lies: a point of it at `local` is at `rot * local +
/// shift`.
#[derive(Debug, Clone, Copy)]
struct Frame {
    rot: Mat3,
    shift: Vec3,
}

impl Frame {
    /// On the lattice's axes, its top on a voxel plane.
    const AXES: Frame = Frame { rot: Mat3::IDENTITY, shift: Vec3::ZERO };

    /// Turned `turn` degrees in its own plane, then tilted `tilt` degrees
    /// about `axis`, then moved by `shift`.
    fn new(axis: Vec3, tilt: f32, turn: f32, shift: Vec3) -> Self {
        let tilt = match axis.try_normalize() {
            Some(axis) => Mat3::from_axis_angle(axis, tilt.to_radians()),
            None => Mat3::IDENTITY,
        };
        Self { rot: tilt * Mat3::from_rotation_y(turn.to_radians()), shift }
    }

    fn to_local(self, world: Vec3) -> Vec3 {
        self.rot.transpose() * (world - self.shift)
    }

    fn to_world(self, local: Vec3) -> Vec3 {
        self.rot * local + self.shift
    }
}

/// A plate whose top is local y = 0, in `frame`, its signed distance
/// `shape` adds to.
fn body(voxel: f32, frame: Frame, shape: impl Fn(Vec3, f32) -> f32 + Sync) -> Volume {
    let mut volume = Volume::new(voxel);
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for corner in 0..8 {
        let local = Vec3::new(
            if corner & 1 == 0 { -HALF - 1.0 } else { HALF + 1.0 },
            if corner & 2 == 0 { -DEPTH - 1.0 } else { 4.5 },
            if corner & 4 == 0 { -HALF - 1.0 } else { HALF + 1.0 },
        );
        let world = frame.to_world(local);
        (lo, hi) = (lo.min(world), hi.max(world));
    }
    volume.edit_box(lo, hi, move |world, _| {
        let p = frame.to_local(world);
        let slab = p.y.max(-DEPTH - p.y).max(p.x.abs() - HALF).max(p.z.abs() - HALF);
        (shape(p, slab) / voxel).clamp(INSIDE, OUTSIDE)
    });
    volume.take_dirty(&mut Vec::new());
    volume
}

/// The voxel of the surface under the plate's (x, z), looked for from
/// `above` it along the way it faces.
fn down(volume: &Volume, frame: Frame, x: f32, z: f32, above: f32) -> Option<IVec3> {
    let voxel = volume.voxel_size();
    let way = -(frame.rot * Vec3::Y);
    let mut at = frame.to_world(Vec3::new(x, above, z));
    for _ in 0..((above + DEPTH) / (0.5 * voxel)) as usize {
        let next = at + way * (0.5 * voxel);
        if volume.sample_world(next) < 0.0 {
            let nearer = if volume.sample_world(at).abs() < volume.sample_world(next).abs() {
                at
            } else {
                next
            };
            return Some((nearer / voxel).round().as_ivec3());
        }
        at = next;
    }
    None
}

/// A drybrush at the default catch, with no direction of travel.
fn dry() -> Drybrush {
    Drybrush { catch: 0.6, streak: 0.0, ..Drybrush::default() }
}

/// A top on the plate: its shape, and how wide it is at its narrowest.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Top {
    Round,
    Square,
    /// Twice as long as wide, and at least 3 mm longer.
    Oblong,
    /// From one edge of the plate to the other.
    Ridge,
    /// A strap round a cylinder of 3 mm lying on the plate, 0.4 mm proud of
    /// it.
    Strap,
}

/// How far the strap's cylinder stands over the plate, and the strap over
/// it, millimetres.
const CYLINDER: f32 = 3.0;
const PROUD: f32 = 0.4;

impl Top {
    /// The plate with this top `width` mm wide on it: its signed distance.
    fn solid(self, width: f32, p: Vec3, slab: f32) -> f32 {
        let half = 0.5 * width;
        let boxy =
            |hx: f32, hz: f32| (p.x.abs() - hx).max(p.z.abs() - hz).max(p.y - TALL).max(-p.y - 1.0);
        match self {
            Top::Round => {
                slab.min((Vec3::new(p.x, 0.0, p.z).length() - half).max(p.y - TALL).max(-p.y - 1.0))
            }
            Top::Square => slab.min(boxy(half, half)),
            Top::Oblong => slab.min(boxy(half, (width).max(half + 1.5))),
            Top::Ridge => slab.min(boxy(half, HALF + 2.0)),
            Top::Strap => {
                let across = Vec3::new(0.0, p.y, p.z).length();
                let cylinder = (across - CYLINDER).max(p.x.abs() - 6.0);
                let strap = (across - CYLINDER - PROUD).max(p.x.abs() - half);
                slab.min(cylinder).min(strap)
            }
        }
    }

    /// The places of its top face more than [`INSET`] in from its rim, a
    /// voxel apart, each with how far over the plate to look for it from.
    fn interior(self, width: f32, voxel: f32) -> Vec<(f32, f32, f32)> {
        let half = 0.5 * width - INSET;
        let long = match self {
            Top::Oblong => (width).max(0.5 * width + 1.5) - INSET,
            Top::Ridge => 3.0,
            // Round the cylinder, as far as the strap faces within 30
            // degrees of straight up.
            Top::Strap => 0.5 * (CYLINDER + PROUD),
            Top::Round | Top::Square => half,
        };
        let (nx, nz) = ((half / voxel).floor() as i32, (long / voxel).floor() as i32);
        let mut out = Vec::new();
        for i in -nx..=nx {
            for j in -nz..=nz {
                let (x, z) = (i as f32 * voxel, j as f32 * voxel);
                if self == Top::Round && (x * x + z * z).sqrt() > half {
                    continue;
                }
                out.push((x, z, if self == Top::Strap { CYLINDER + PROUD + 1.0 } else { 3.5 }));
            }
        }
        out
    }
}

/// The least and the mean a default drybrush of `brush` mm lays over the
/// interior of `top`, `width` mm wide, on a plate in `frame`.
fn caught(top: Top, width: f32, brush: f32, voxel: f32, frame: Frame) -> (f32, f32) {
    let volume = body(voxel, frame, move |p, slab| top.solid(width, p, slab));
    let ball = ball_for(voxel, brush);
    let places = top.interior(width, voxel);
    let voxels: Vec<IVec3> =
        places.iter().filter_map(|&(x, z, above)| down(&volume, frame, x, z, above)).collect();
    assert_eq!(voxels.len(), places.len(), "every place of the interior is on the surface");
    let (lo, hi) =
        voxels.iter().fold((IVec3::MAX, IVec3::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    let margin = Vec3::splat(2.0 * voxel);
    let relief =
        volume.relief_near(ball, lo.as_vec3() * voxel - margin, hi.as_vec3() * voxel + margin);
    let (mut least, mut sum) = (f32::INFINITY, 0.0);
    for at in &voxels {
        let amount = dry().amount(raised(volume.rolled_at(&relief, *at, ball)), 0.5, 0.5, 1.0);
        least = least.min(amount);
        sum += amount;
    }
    (least, sum / voxels.len() as f32)
}

/// What is no top: the floor of a dish, the floor of a groove, and the
/// middle of a panel between engraved lines so wide.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Bare {
    /// A dish 3 mm round and 1.5 deep.
    Dish,
    /// A groove 1 mm wide and half a millimetre deep.
    Groove,
    /// Lines so wide and 0.3 mm deep every 3 mm, both ways.
    Panels(f32),
}

impl Bare {
    fn solid(self, p: Vec3, slab: f32) -> f32 {
        match self {
            Bare::Dish => slab.max(-((p - Vec3::new(0.0, 1.5, 0.0)).length() - 3.0)),
            Bare::Groove => slab.max(-((p.x.abs() - 0.5).max(-0.5 - p.y))),
            Bare::Panels(width) => {
                let fx = p.x - (p.x / 3.0).round() * 3.0;
                let fz = p.z - (p.z / 3.0).round() * 3.0;
                let gx = (fx.abs() - width * 0.5).max(-0.3 - p.y);
                let gz = (fz.abs() - width * 0.5).max(-0.3 - p.y);
                slab.max(-gx).max(-gz)
            }
        }
    }

    /// The places that are to stay bare, a voxel apart.
    fn places(self, voxel: f32) -> Vec<(f32, f32)> {
        let (centre, hx, hz) = match self {
            Bare::Dish => (Vec3::ZERO, 2.0, 2.0),
            Bare::Groove => (Vec3::ZERO, 0.2, 3.0),
            Bare::Panels(_) => (Vec3::new(1.5, 0.0, 1.5), 0.6, 0.6),
        };
        let (nx, nz) = ((hx / voxel).floor() as i32, (hz / voxel).floor() as i32);
        let mut out = Vec::new();
        for i in -nx..=nx {
            for j in -nz..=nz {
                let (x, z) = (i as f32 * voxel, j as f32 * voxel);
                if self == Bare::Dish && (x * x + z * z).sqrt() > hx {
                    continue;
                }
                out.push((centre.x + x, centre.z + z));
            }
        }
        out
    }
}

/// What is read over what is to stay bare.
#[derive(Debug, Clone, Copy, Default)]
struct Read {
    /// The most of a top any place of it reads.
    stands: f32,
    /// The most a default drybrush lays on it.
    laid: f32,
    /// The most it would lay by the reading of tops alone, with no
    /// convexity: what this pull request adds to main.
    by_tops: f32,
}

/// What is read over what is to stay bare of `bare`, under a brush of
/// `brush` mm of radius, on a plate in `frame`.
fn read_bare(bare: Bare, brush: f32, voxel: f32, frame: Frame) -> Read {
    let volume = body(voxel, frame, move |p, slab| bare.solid(p, slab));
    let ball = ball_for(voxel, brush);
    let voxels: Vec<IVec3> =
        bare.places(voxel).iter().filter_map(|&(x, z)| down(&volume, frame, x, z, 3.5)).collect();
    let (lo, hi) =
        voxels.iter().fold((IVec3::MAX, IVec3::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    let margin = Vec3::splat(2.0 * voxel);
    let relief =
        volume.relief_near(ball, lo.as_vec3() * voxel - margin, hi.as_vec3() * voxel + margin);
    let mut read = Read::default();
    for at in &voxels {
        let rolled = volume.rolled_at(&relief, *at, ball);
        read.stands = read.stands.max(rolled.stands);
        read.laid = read.laid.max(dry().amount(raised(rolled), 0.5, 0.5, 1.0));
        read.by_tops = read.by_tops.max(dry().amount(TOP_SHARE * rolled.stands, 0.5, 0.5, 1.0));
    }
    read
}

/// A motion of the plate: a tilt of up to 40 degrees about any axis, a turn
/// in its own plane, and a shift of any fraction of a voxel each way.
fn any_frame() -> impl Strategy<Value = (Vec3, f32, f32, Vec3)> {
    (
        (-1.0f32..1.0, -1.0f32..1.0, -1.0f32..1.0),
        0.0f32..40.0,
        0.0f32..360.0,
        (0.0f32..1.0, 0.0f32..1.0, 0.0f32..1.0),
    )
        .prop_map(|(axis, tilt, turn, shift)| (Vec3::from(axis), tilt, turn, Vec3::from(shift)))
}

fn any_top() -> impl Strategy<Value = Top> {
    prop_oneof![
        Just(Top::Round),
        Just(Top::Square),
        Just(Top::Oblong),
        Just(Top::Ridge),
        Just(Top::Strap)
    ]
}

fn any_bare() -> impl Strategy<Value = Bare> {
    prop_oneof![
        Just(Bare::Dish),
        Just(Bare::Groove),
        Just(Bare::Panels(0.3)),
        Just(Bare::Panels(0.5)),
        Just(Bare::Panels(0.7))
    ]
}

/// What a default drybrush lays on a whole top, measured on the axes: the
/// floor every place of one is caught at, whatever its rims add. (A whole
/// top reads 0.98 of one, and counts for [`TOP_SHARE`] of a crest.)
const WHOLE: f32 = 0.75;

/// How far under a whole top's the least laid over a moved top's interior
/// may fall, at a tenth of a millimetre a voxel or finer, and at a quarter.
///
/// Measured over 920 motions (`what_tops_read_off_the_lattice`, 300 a voxel
/// size over the whole range of widths and 160 more from eight tenths of
/// the brush's radius to the radius). At a tenth of a millimetre no top
/// fell short at all but one strap as wide as the radius itself, by 0.05:
/// a tenth is held. At a quarter of a millimetre 4 of the first 300 fell
/// more than 0.05 short, the worst an oblong 1.7 mm wide under a 2.1 mm
/// brush by 0.17, and of the 160 wide ones one ridge by 0.11: a tenth is
/// not had there, and what is held is that none is bare.
///
/// What limits it at a quarter of a millimetre: under a brush near 2 mm
/// the ball is 1.07 mm, its lattice is the voxels' own, the places a line
/// is read at are 0.21 mm apart, nearer than the nodes they are read
/// from, and a whole step is an eighth of a millimetre, half a voxel
/// (arithmetic, from `ball_for`, `lattice_for` and the constants of
/// `far_field`). A rim is then placed to within a voxel, a fifth of such a
/// top's half width. And at any voxel size a top is whole to 1.2 times the
/// brush's radius across the line it is read on, and of the eight ways it
/// is read one lies within 22.5 degrees of straight across, where a top
/// as wide as the radius is 1.08 times it (arithmetic: one over the
/// cosine): the last tenth of the range has little margin left.
///
/// The bound is under a whole top's and not under the reading on the
/// axes, where that is more: a top under half the radius wide reads 1.00
/// on the axes, its rims inside the ball and caught as edges are, and 0.75
/// turned. That is the convexity's reading, as it is on main.
const SHORT: f32 = 0.1;
const SHORT_AT_A_QUARTER: f32 = 0.25;

/// Whether `top`, moved, is caught as a whole top is: an error that says
/// what it read where not.
fn held(top: Top, width: f32, brush: f32, voxel: f32, frame: Frame) -> Result<(), String> {
    let on_axes = caught(top, width, brush, voxel, Frame::AXES);
    let moved = caught(top, width, brush, voxel, frame);
    if on_axes.0 < WHOLE - SHORT {
        return Err(format!("on the axes the least laid is {:.2}", on_axes.0));
    }
    let short = if voxel > 0.2 { SHORT_AT_A_QUARTER } else { SHORT };
    if moved.0 < WHOLE - short {
        return Err(format!(
            "moved, the least laid is {:.2} (mean {:.2}); on the axes {:.2} (mean {:.2})",
            moved.0, moved.1, on_axes.0, on_axes.1
        ));
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// Review two of pull request 256, findings 1 and 2: a top that read
    /// whole with its faces on voxel planes had bare stripes across it with
    /// the plate raised three tenths of a voxel (an oblong 2 by 8 mm at a
    /// tenth of a millimetre: 248 of 1125 places of its interior under 0.5,
    /// the least 0.00) and bare notches inside its rim tilted or turned.
    /// Its reading was made at the nodes of the ball's lattice and carried
    /// to the surface between them, and which nodes read the face and which
    /// the wall beside it went by where the face lay among them. A top is
    /// read at each voxel of the surface, at the surface's own foot. See
    /// [`SHORT`] for the bound and what limits it.
    #[test]
    fn a_top_is_caught_wherever_it_falls_on_the_lattice(
        top in any_top(),
        share in 0.0f32..=1.0,
        brush in 2.0f32..4.0,
        (axis, tilt, turn, shift) in any_frame(),
        coarse in any::<bool>(),
    ) {
        let voxel = if coarse { 0.25 } else { 0.1 };
        let width = 1.0 + share * (brush - 1.0);
        let frame = Frame::new(axis, tilt, turn, shift * voxel);
        if let Err(what) = held(top, width, brush, voxel, frame) {
            prop_assert!(false, "{top:?} {width:.2} mm wide under a {brush:.2} mm brush at {voxel} mm: {what}");
        }
    }

    /// The same motions for what is no top. The floor of a dish and of a
    /// groove take nothing under either brush. The middle of a panel
    /// between engraved lines takes nothing by the reading of tops where
    /// the lines are 0.3 mm wide, and under a 4 mm brush where they are
    /// 0.5 mm wide no more than 0.3 (measured: 0.17 in one motion of 35 at
    /// a quarter of a millimetre, where a line is two voxels and one node
    /// of the ball's lattice wide; nothing at a tenth). What it takes by
    /// the convexity it takes on main: the review's finding 3, 0.13 to 0.58
    /// at a quarter of a millimetre, is main's own reading (0.12 to 0.55
    /// there on main, and up to 0.74 turned).
    ///
    /// Not held, and printed by `what_reads_between_lines`: a line 0.5 mm
    /// wide under a 2 mm brush and one 0.7 mm wide under either are wider
    /// than the fine line of the gap rule (a quarter of the ball's radius),
    /// so in part gaps, and the panels between them in part tops.
    #[test]
    fn what_is_no_top_stays_bare_wherever_it_falls(
        bare in any_bare(),
        wide in any::<bool>(),
        (axis, tilt, turn, shift) in any_frame(),
        coarse in any::<bool>(),
    ) {
        let voxel = if coarse { 0.25 } else { 0.1 };
        let brush = if wide { 4.0 } else { 2.0 };
        let read = read_bare(bare, brush, voxel, Frame::new(axis, tilt, turn, shift * voxel));
        match bare {
            Bare::Dish | Bare::Groove => {
                prop_assert!(read.laid < 0.01 && read.stands < 0.1, "{bare:?} under a {brush} mm brush at {voxel} mm: {read:?}");
            }
            Bare::Panels(line) if line < 0.4 => {
                prop_assert!(read.by_tops < 0.01, "lines {line} mm under a {brush} mm brush at {voxel} mm: {read:?}");
            }
            Bare::Panels(line) if line < 0.6 && wide => {
                prop_assert!(read.by_tops < 0.3, "lines {line} mm under a {brush} mm brush at {voxel} mm: {read:?}");
            }
            Bare::Panels(_) => {}
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// The same at a sixteenth of a millimetre a voxel, where review two
    /// found the square (0.46), the oblong (0.58) and the ridge (0.48) under
    /// 0.75 on the axes themselves.
    #[test]
    #[ignore = "slow: a plate of 15 million voxels a case"]
    fn a_top_is_caught_wherever_it_falls_at_a_sixteenth_of_a_millimetre(
        top in any_top(),
        share in 0.0f32..=1.0,
        brush in 2.0f32..4.0,
        (axis, tilt, turn, shift) in any_frame(),
    ) {
        let voxel = 0.0625;
        let width = 1.0 + share * (brush - 1.0);
        let frame = Frame::new(axis, tilt, turn, shift * voxel);
        if let Err(what) = held(top, width, brush, voxel, frame) {
            prop_assert!(false, "{top:?} {width:.2} mm wide under a {brush:.2} mm brush: {what}");
        }
    }
}

/// Review two of pull request 256, finding 3: with the plate raised 0.6
/// to 0.9 of a voxel at a quarter of a millimetre, the middle of a panel
/// between lines 0.5 mm wide took 0.13, 0.38, 0.51 and 0.58 under a 4 mm
/// drybrush. Main takes 0.12, 0.34, 0.55 and 0.50 there (the review's
/// probe run on main at 4fb814d): it is the convexity's reading, and is
/// left as it is. This holds what is this pull request's: at every
/// height the panel reads next to nothing of a top (0.01 to 0.08), and by
/// that alone takes nothing.
#[test]
fn a_panels_middle_is_no_top_at_any_height_on_the_lattice() {
    for tenth in 0..10 {
        let shift = Vec3::new(0.0, tenth as f32 * 0.1 * 0.25, 0.0);
        let read = read_bare(Bare::Panels(0.5), 4.0, 0.25, Frame { rot: Mat3::IDENTITY, shift });
        assert!(
            read.stands < 0.2 && read.by_tops < 0.01,
            "raised {tenth} tenths of a voxel: {read:?}"
        );
    }
}

/// How much of a top the middle of a round top `across` mm wide reads
/// with a moat `moat` mm wide round it and ground as high as it past the
/// moat, under a 4 mm brush, tilted 12 degrees and off the lattice. Every
/// line through its middle crosses the moat straight.
fn moated(across: f32, moat: f32, voxel: f32) -> f32 {
    let frame =
        Frame::new(Vec3::new(1.0, 0.0, 0.6), 12.0, 20.0, Vec3::new(0.37, 0.61, 0.23) * voxel);
    let volume = body(voxel, frame, move |p, slab| {
        let out = Vec3::new(p.x, 0.0, p.z).length();
        let moat = (out - 0.5 * across).min(0.5 * across + moat - out);
        slab.min((p.y - TALL).max(-p.y - 1.0).max(moat))
    });
    let ball = ball_for(voxel, 4.0);
    let places = [(0.0, 0.0), (0.2, 0.0), (-0.2, 0.0), (0.0, 0.2), (0.0, -0.2)];
    let voxels: Vec<IVec3> =
        places.iter().filter_map(|&(x, z)| down(&volume, frame, x, z, 3.5)).collect();
    assert_eq!(voxels.len(), places.len());
    let relief = volume.relief(ball);
    voxels.iter().map(|at| volume.rolled_at(&relief, *at, ball).stands).sum::<f32>()
        / voxels.len() as f32
}

/// The gap rule, held from above as well as from below, under a 4 mm
/// brush: a fall that comes back up within what is read is a gap by its
/// width, from a fine line a quarter of the brush's radius wide (1 mm: no
/// gap) to the radius (4 mm: a whole one), and a top is one by the gaps on
/// both sides of it together. A round top 1.8 mm across in a moat: with
/// the moat 0.8 mm wide (a fine line) it is no top, the ground past the
/// moat one form with it; with it 2.8 mm wide (0.6 of a gap each side, so
/// 0.36 of a top: arithmetic) it reads 0.50 and 0.34 of one at a quarter
/// and a tenth of a millimetre.
///
/// Review two widened the fine line to 0.9 of the radius and the gap to 3
/// and no test failed. This one does then (0.00 in the wide moat), and
/// with the gap made as small as half the radius (0.98). It does not with
/// the fine line made a tenth of the radius (0.57 and 0.42): the fine
/// line's width is held from above only.
///
/// The rule decides this little elsewhere, and that is the reading's own
/// since round one ("a top is as much a top as its most such line
/// reads"): a line askew to a gap is longer in it, is still in it where
/// the reading ends, and takes its near side for a rim. Three ridges 3 mm
/// wide and 2 mm apart read 0.23 and 0.16 of a top in the middle one with
/// the rule as it is and 0.21 and 0.13 with it widened as the review did
/// (measured, at a quarter and a tenth of a millimetre).
#[test]
fn a_gap_counts_by_its_width_from_above_and_from_below() {
    for voxel in [0.25_f32, 0.1] {
        let (fine, part) = (moated(1.8, 0.8, voxel), moated(1.8, 2.8, voxel));
        println!("at {voxel} mm: a moat 0.8 mm wide {fine:.2}, 2.8 mm {part:.2}");
        assert!(fine < 0.15, "at {voxel} mm, a top in a fine moat reads {fine:.2} of a top");
        assert!(
            (0.25..=0.75).contains(&part),
            "at {voxel} mm, a top in a moat 0.6 of a gap wide reads {part:.2} of a top"
        );
    }
}

/// Review two of pull request 256, finding 4. A rivet 0.8 mm across on the
/// floor of a trench 2.2 mm wide and 1 mm deep, and one as large in the
/// open. A film whose Pooling Reach is 2 or 4 mm cannot touch the one in
/// the trench (its ball rests on the trench's sides, 0.27 and 0.45 mm over
/// the rivet: arithmetic), and pools on it as it does on the floor beside
/// it, as main did; round three thinned it as if it stood free (0.10 to
/// 0.15 at reach 4 on the review's fixture, where main's formula gives
/// 0.82 to 0.86), its edge read under the 1 mm ball and let go by the 1 mm
/// ball's depth alone. The one in the open is thinned at every reach,
/// which is round three's mend and is kept; and at a reach of 1 mm, whose
/// ball goes into the trench, the one in it is thinned too.
#[test]
fn a_detail_the_reachs_ball_cannot_touch_stays_in_the_pool() {
    let voxel = 0.1;
    for frame in [Frame::AXES, Frame::new(Vec3::Y, 0.0, 20.0, Vec3::new(0.37, 0.61, 0.23) * voxel)]
    {
        let mut volume = body(voxel, frame, |p, slab| {
            let trench = (p.x.abs() - 1.1).max(-1.0 - p.y).max(p.z.abs() - 6.0);
            let rivet = |centre: Vec3, top: f32| {
                let q = p - centre;
                (Vec3::new(q.x, 0.0, q.z).length() - 0.4).max(p.y - top).max(top - 1.0 - p.y)
            };
            slab.max(-trench).min(rivet(Vec3::ZERO, -0.6)).min(rivet(Vec3::new(5.0, 0.0, 0.0), 0.4))
        });
        // As the application reads it: the body's own reach, and the
        // crease its films pool by.
        let mut crease = |reach: f32, x: f32| {
            volume.set_pooling_reach(reach);
            let mut sum = 0.0;
            for (dx, dz) in [(0.0, 0.0), (0.1, 0.0), (-0.1, 0.0), (0.0, 0.1), (0.0, -0.1)] {
                let at = down(&volume, frame, x + dx, dz, 3.5).expect("the rivet's top");
                sum += volume.crease_at(at);
            }
            sum / 5.0
        };
        for reach in [2.0_f32, 4.0] {
            let (sunk, free) = (crease(reach, 0.0), crease(reach, 5.0));
            println!("reach {reach}: in the trench {sunk:.2}, in the open {free:.2}");
            assert!(sunk > 0.5, "at reach {reach} the rivet in the trench takes {sunk:.2}");
            assert!(free < -0.3, "at reach {reach} the rivet in the open takes {free:.2}");
        }
        let (sunk, free) = (crease(1.0, 0.0), crease(1.0, 5.0));
        println!("reach 1: in the trench {sunk:.2}, in the open {free:.2}");
        assert!(sunk < 0.0, "at reach 1 the rivet in the trench takes {sunk:.2}");
        assert!(free < -0.3, "at reach 1 the rivet in the open takes {free:.2}");
    }
}

/// What tops read over many motions, a line each: for the bound of
/// `a_top_is_caught_wherever_it_falls_on_the_lattice`. `HANI_MOTION_CASES`
/// a voxel size (40), `HANI_MOTION_VOXELS` (0.25,0.1), and
/// `HANI_MOTION_SHARE` for the least share of the way from 1 mm to the
/// brush's radius (0).
#[test]
#[ignore = "a measurement"]
fn what_tops_read_off_the_lattice() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
    let number = |name: &str, or: f32| -> f32 {
        std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(or)
    };
    let voxels: Vec<f32> = std::env::var("HANI_MOTION_VOXELS")
        .map(|v| v.split(',').filter_map(|x| x.parse().ok()).collect())
        .unwrap_or_else(|_| vec![0.25, 0.1]);
    let least_share = number("HANI_MOTION_SHARE", 0.0);
    let mut runner = TestRunner::new_with_rng(
        Config::default(),
        TestRng::from_seed(RngAlgorithm::ChaCha, &[7; 32]),
    );
    for voxel in voxels {
        for _ in 0..number("HANI_MOTION_CASES", 40.0) as usize {
            let (top, share, brush, (axis, tilt, turn, shift)) =
                (any_top(), 0.0f32..1.0, 2.0f32..4.0, any_frame())
                    .new_tree(&mut runner)
                    .expect("a case")
                    .current();
            let width = 1.0 + (least_share + share * (1.0 - least_share)) * (brush - 1.0);
            let on_axes = caught(top, width, brush, voxel, Frame::AXES);
            let moved =
                caught(top, width, brush, voxel, Frame::new(axis, tilt, turn, shift * voxel));
            println!(
                "v{voxel} {top:?} width {width:.2} brush {brush:.2} ({:.2} of it) tilt {tilt:.0} turn {turn:.0}: on axes {:.2} mean {:.2}, moved {:.2} mean {:.2}, short {:.2}",
                width / brush,
                on_axes.0,
                on_axes.1,
                moved.0,
                moved.1,
                WHOLE - moved.0
            );
        }
    }
}

/// What the middle of a panel between engraved lines reads over many
/// motions, with the dish and the groove: a line each.
#[test]
#[ignore = "a measurement"]
fn what_reads_between_lines() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
    let cases: usize =
        std::env::var("HANI_MOTION_CASES").ok().and_then(|n| n.parse().ok()).unwrap_or(20);
    let mut runner = TestRunner::new_with_rng(
        Config::default(),
        TestRng::from_seed(RngAlgorithm::ChaCha, &[9; 32]),
    );
    for voxel in [0.25_f32, 0.1] {
        for _ in 0..cases {
            let (bare, brush, (axis, tilt, turn, shift)) =
                (any_bare(), prop_oneof![Just(2.0f32), Just(4.0f32)], any_frame())
                    .new_tree(&mut runner)
                    .expect("a case")
                    .current();
            let read = read_bare(bare, brush, voxel, Frame::new(axis, tilt, turn, shift * voxel));
            println!(
                "v{voxel} {bare:?} brush {brush} tilt {tilt:.0} turn {turn:.0}: most stands {:.2} laid {:.2} by tops {:.2}",
                read.stands, read.laid, read.by_tops
            );
        }
    }
}
