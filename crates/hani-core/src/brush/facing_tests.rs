// SPDX-License-Identifier: AGPL-3.0-only

//! What a stamp of each touch leaves on the far side of a form thinner than
//! the brush, and round its edges (issue 648).

use glam::{IVec3, Vec3};
use proptest::prelude::*;

use super::*;
use crate::brick::{INSIDE, OUTSIDE};
use crate::brush::{Brush, BrushDirection, BrushKind, Stamp, Symmetry};
use crate::mesh::{BrickMesh, MeshScratch};
use crate::paint::Finish;
use crate::paint::catch::{Drybrush, Sponge};
use crate::paint::field::{BARE, PaintField, Rgba};
use crate::paint::layers::Blend;
use crate::paint::stroke::{Catch, Lay, Mode, PaintStroke, Pigment};
use crate::testing::float_in;
use crate::volume::Volume;
use crate::volume::plan::{Visit, visits_of};

const VOXEL: f32 = 0.5;
pub(in crate::brush) const RED: Rgba = [200, 30, 20, 255];
const GREEN: Rgba = [30, 160, 40, 255];
pub(in crate::brush) const BLUE: Rgba = [20, 40, 210, 255];

/// Every way paint is laid by a stamp's reach. A wash and a contrast are a
/// loaded brush here: their layer's blend pools them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::brush) enum Touch {
    Loaded,
    Erase,
    Varnish,
    Drybrush,
    Sponge,
    Smooth,
}

const TOUCHES: [Touch; 6] =
    [Touch::Loaded, Touch::Erase, Touch::Varnish, Touch::Drybrush, Touch::Sponge, Touch::Smooth];

impl Touch {
    /// One stroke of it through `stamps`, as one step of undo.
    pub(in crate::brush) fn stroke(
        self,
        volume: &mut Volume,
        radius: f32,
        stamps: &[Stamp],
        symmetry: Symmetry,
    ) {
        self.stroke_about(volume, radius, stamps, symmetry, Vec3::ZERO);
    }

    /// The same, with the mirrors' planes through `middle`.
    pub(in crate::brush) fn stroke_about(
        self,
        volume: &mut Volume,
        radius: f32,
        stamps: &[Stamp],
        symmetry: Symmetry,
        middle: Vec3,
    ) {
        self.stroke_timed(volume, radius, stamps, symmetry, middle);
    }

    /// The same, and how long each stamp took, in ms.
    pub(in crate::brush) fn stroke_timed(
        self,
        volume: &mut Volume,
        radius: f32,
        stamps: &[Stamp],
        symmetry: Symmetry,
        middle: Vec3,
    ) -> Vec<f64> {
        let brush = Brush { kind: BrushKind::Paint, radius, strength: 1.0, ..Brush::default() };
        let mode = if self == Touch::Erase { Mode::Erase } else { Mode::Paint };
        let catch = match self {
            Touch::Drybrush => Catch::Raised(Drybrush { streak: 0.0, ..Drybrush::default() }),
            Touch::Sponge => Catch::Specks(Sponge::default()),
            _ => Catch::All,
        };
        let lay = Lay {
            catch,
            seed: 7,
            ..Lay::loaded(Pigment {
                colour: [250, 240, 10],
                finish: Finish::Gloss,
                opacity: 1.0,
                mode,
            })
        };
        let mut stroke = PaintStroke::new();
        volume.begin_stroke();
        let lay = |stamp| {
            let started = web_time::Instant::now();
            if self == Touch::Smooth {
                stroke.smooth_symmetric(volume, &brush, stamp, symmetry, middle);
            } else {
                stroke.stamp_symmetric(volume, &brush, stamp, &lay, symmetry, middle);
            }
            started.elapsed().as_secs_f64() * 1e3
        };
        stamps.iter().map(lay).collect()
    }

    /// What a voxel holds before the stroke, of the two paints given: on a
    /// layer of varnish two amounts of one finish.
    fn under(self, rgba: Rgba) -> Rgba {
        match self {
            Touch::Varnish if rgba == BARE => BARE,
            Touch::Varnish => Finish::Matte.coat(if rgba == RED { 255 } else { 120 }),
            _ => rgba,
        }
    }
}

pub(in crate::brush) fn on(at: Vec3, normal: Vec3) -> Stamp {
    Stamp::new(at, normal.normalize(), BrushDirection::Add)
}

/// A solid by its distance in millimetres, inside a box of 12 mm about the
/// middle, with `paint` on it.
pub(in crate::brush) fn solid(
    voxel: f32,
    varnish: bool,
    distance: impl Fn(Vec3) -> f32 + Sync,
    paint: impl Fn(IVec3) -> Rgba + Sync,
) -> Volume {
    let mut volume = Volume::new(voxel);
    volume.edit_box(Vec3::splat(-12.0), Vec3::splat(12.0), |at, _| {
        (distance(at) / voxel).clamp(INSIDE, OUTSIDE)
    });
    if varnish {
        volume.add_layer("Varnish", Blend::Varnish).expect("room");
    }
    let reach = IVec3::splat((12.0 / voxel) as i32);
    volume.edit_paint(-reach, reach, |voxel, _, _, _| paint(voxel));
    volume
}

/// The distance to a box of these half sides.
pub(in crate::brush) fn slab(at: Vec3, half: Vec3) -> f32 {
    let out = at.abs() - half;
    out.max(Vec3::ZERO).length() + out.max_element().min(0.0)
}

/// The paint of every voxel that can hold some.
pub(in crate::brush) fn paint_of(volume: &Volume) -> Vec<(IVec3, Rgba)> {
    let reach = (12.0 / volume.voxel_size()) as i32;
    let side = move || -reach..=reach;
    side()
        .flat_map(|z| side().flat_map(move |y| side().map(move |x| IVec3::new(x, y, z))))
        .filter(|voxel| PaintField::paintable(volume.sample_voxel(*voxel)))
        .map(|voxel| (voxel, volume.paint().at(voxel)))
        .collect()
}

fn slope_at(volume: &Volume, voxel: IVec3) -> Vec3 {
    crate::surface::gradient(|at| volume.sample_voxel(at), voxel)
}

/// A ball of 2 mm under a stamp of 6 mm, the review's own probe: the half
/// away from the stamp is as it was to the bit, painted or bare, and undo
/// puts back the half that is not. 609 voxels of it changed until issue
/// 648, by Loaded and by Smooth alike.
#[test]
fn a_stamp_leaves_the_back_of_a_small_ball_as_it_was() {
    for touch in TOUCHES {
        for behind in [BLUE, BARE] {
            let two = |voxel: IVec3| match voxel {
                voxel if voxel.z < 0 => touch.under(behind),
                voxel if voxel.x < 0 => touch.under(RED),
                _ => touch.under(GREEN),
            };
            let mut volume = solid(VOXEL, touch == Touch::Varnish, |at| at.length() - 2.0, two);
            let before = paint_of(&volume);
            touch.stroke(&mut volume, 6.0, &[on(Vec3::Z * 2.0, Vec3::Z)], Symmetry::OFF);
            let after = paint_of(&volume);
            let (mut front, mut back) = (0, 0);
            for ((voxel, was), (_, is)) in before.iter().zip(&after) {
                if was != is {
                    *(if voxel.z < 0 { &mut back } else { &mut front }) += 1;
                }
            }
            assert_eq!(back, 0, "{touch:?}, {behind:?} behind: the back changed");
            assert!(front > 20, "{touch:?}, {behind:?} behind: {front} voxels of the front");
            let edit = volume.end_stroke().expect("the front changed");
            volume.apply_edit(edit);
            assert!(paint_of(&volume) == before, "{touch:?}: undo left paint");
        }
    }
}

/// On a flat face, and on a ball much larger than the brush, there is
/// nothing for the rule to take off: it is one to the bit at every voxel in
/// reach, so the paint is the paint there was without it.
#[test]
fn a_flat_and_a_large_ball_take_all_of_it() {
    let shapes: [(&str, Volume, Vec3); 2] = [
        ("a flat", solid(VOXEL, false, |at| slab(at, Vec3::splat(9.0)), |_| BARE), Vec3::Z * 9.0),
        ("a ball", solid(VOXEL, false, |at| at.length() - 9.0, |_| BARE), Vec3::Z * 9.0),
    ];
    for (name, volume, at) in shapes {
        let mut asked = 0;
        for (voxel, _) in paint_of(&volume) {
            if (voxel.as_vec3() * VOXEL).distance(at) < 6.0 {
                assert_eq!(takes(slope_at(&volume, voxel), Vec3::Z), 1.0, "{name}: {voxel}");
                asked += 1;
            }
        }
        assert!(asked > 500, "{name}: {asked} voxels");
    }
}

/// The side of a cube beside an edge a stamp is near, the walls of a groove
/// it is pressed over and the far flank of a ridge it is pressed on the near
/// flank of (45 degrees each) are painted as far as the brush goes: none of
/// the surface there is refused any.
#[test]
fn paint_goes_round_an_edge() {
    let ridge = |at: Vec3| {
        let flank = (at.y + at.x.abs() - 1.5) * std::f32::consts::FRAC_1_SQRT_2;
        at.y.min(flank).max(slab(at, Vec3::splat(9.0)))
    };
    let groove =
        |at: Vec3| at.y.max(-(at.x.abs() - 1.2).max(-1.5 - at.y)).max(slab(at, Vec3::splat(9.0)));
    let cube = |at: Vec3| slab(at, Vec3::splat(6.0));
    type Within = fn(Vec3) -> bool;
    let cases: [(&str, Volume, Stamp, Within); 3] = [
        (
            "a cube's side",
            solid(VOXEL, false, cube, |_| BARE),
            on(Vec3::new(4.0, 0.0, 6.0), Vec3::Z),
            |at| at.x > 5.6 && at.y.abs() < 2.0 && at.z > 2.0,
        ),
        ("a groove", solid(VOXEL, false, groove, |_| BARE), on(Vec3::ZERO, Vec3::Y), |at| {
            at.x.abs() < 1.6 && at.y < 0.1 && at.y > -2.0 && at.z.abs() < 2.0
        }),
        (
            "a ridge",
            solid(VOXEL, false, ridge, |_| BARE),
            on(Vec3::new(0.75, 0.75, 0.0), Vec3::new(1.0, 1.0, 0.0)),
            |at| at.x < 0.0 && at.x > -1.2 && at.y > 0.2 && at.z.abs() < 1.0,
        ),
    ];
    for (name, mut volume, stamp, within) in cases {
        Touch::Loaded.stroke(&mut volume, 5.0, &[stamp], Symmetry::OFF);
        let surface: Vec<u8> = paint_of(&volume)
            .into_iter()
            .filter(|(voxel, _)| volume.sample_voxel(*voxel).abs() < 0.75)
            .filter(|(voxel, _)| within(voxel.as_vec3() * VOXEL))
            .map(|(_, rgba)| rgba[3])
            .collect();
        assert!(surface.len() > 10, "{name}: {} voxels", surface.len());
        assert!(surface.iter().all(|alpha| *alpha > 90), "{name}: {surface:?}");
    }
}

/// A stroke from one face of a wall over its rim and down the other leaves
/// no gap: every voxel of the surface along the middle of it has the most of
/// a coat.
#[test]
fn a_stroke_over_the_rim_of_a_wall_leaves_no_gap() {
    for thick in [1.0_f32, 2.0, 4.0] {
        let half = thick * 0.5;
        let wall = move |at: Vec3| slab(at, Vec3::new(8.0, 5.0, half));
        let mut volume = solid(VOXEL, false, wall, |_| BARE);
        let mut stamps = Vec::new();
        for step in 0..=12 {
            stamps.push(on(Vec3::new(0.0, step as f32 * 0.4, half), Vec3::Z));
        }
        stamps.push(on(Vec3::new(0.0, 5.0, half), Vec3::new(0.0, 1.0, 1.0)));
        stamps.push(on(Vec3::new(0.0, 5.0, 0.0), Vec3::Y));
        stamps.push(on(Vec3::new(0.0, 5.0, -half), Vec3::new(0.0, 1.0, -1.0)));
        for step in (0..=12).rev() {
            stamps.push(on(Vec3::new(0.0, step as f32 * 0.4, -half), -Vec3::Z));
        }
        Touch::Loaded.stroke(&mut volume, 2.0, &stamps, Symmetry::OFF);
        for (voxel, rgba) in paint_of(&volume) {
            let at = voxel.as_vec3() * VOXEL;
            if volume.sample_voxel(voxel).abs() <= 1.0 && at.x.abs() < 0.6 && at.y > 0.0 {
                assert!(rgba[3] > 200, "a wall of {thick} mm: {rgba:?} at {at}");
            }
        }
    }
}

/// Every vertex the body is drawn from, which way the surface faces there,
/// and the paint it is drawn with.
fn drawn(volume: &Volume) -> Vec<(Vec3, Vec3, Rgba)> {
    let (mut scratch, mut mesh) = (MeshScratch::new(), BrickMesh::default());
    let mut all = Vec::new();
    for coord in volume.brick_coords() {
        volume.mesh_brick(coord, &mut scratch, &mut mesh);
        for (vertex, rgba) in mesh.vertices.iter().zip(&mesh.paint) {
            all.push((Vec3::from(vertex.position), Vec3::from(vertex.normal), *rgba));
        }
    }
    all
}

/// The mean coverage, 0..=1, a body is drawn with where `within` says, and
/// the least of it.
pub(in crate::brush) fn covered(
    volume: &Volume,
    within: impl Fn(Vec3, Vec3) -> bool,
) -> (f32, f32) {
    let alphas: Vec<f32> = drawn(volume)
        .into_iter()
        .filter(|(at, normal, _)| within(*at, *normal))
        .map(|(_, _, rgba)| f32::from(rgba[3]) / 255.0)
        .collect();
    assert!(alphas.len() > 10, "{} vertices", alphas.len());
    let least = alphas.iter().copied().fold(1.0, f32::min);
    (alphas.iter().sum::<f32>() / alphas.len() as f32, least)
}

/// Walls of one voxel to three, at five places on the lattice, read where
/// they are drawn: at the vertices of the mesh, under the middle of a stamp
/// of a full coat. From two voxels up the near side has all of it and the
/// far side none. A wall of one voxel has one voxel to share: off the
/// lattice its near side is drawn half covered, however many coats it has,
/// and centred on the lattice its far side shows half of it.
#[test]
fn a_wall_of_a_few_voxels_is_drawn_painted_on_the_near_side() {
    for thick in [1.0_f32, 1.5, 2.0, 3.0] {
        for shift in [0.0_f32, 0.1, 0.2, 0.25, 0.4] {
            let wall = move |at: Vec3| {
                slab(at - Vec3::Z * shift * VOXEL, Vec3::new(8.0, 8.0, thick * 0.5 * VOXEL))
            };
            let mut volume = solid(VOXEL, false, wall, |_| BARE);
            let near = Vec3::Z * (shift + thick * 0.5) * VOXEL;
            for _ in 0..3 {
                Touch::Loaded.stroke(&mut volume, 5.0, &[on(near, Vec3::Z)], Symmetry::OFF);
                volume.end_stroke();
            }
            let under = |at: Vec3| at.truncate().length() < 1.5;
            let (_, near) = covered(&volume, |at, normal| under(at) && normal.z > 0.5);
            let (far, _) = covered(&volume, |at, normal| under(at) && normal.z < -0.5);
            let what = format!("a wall of {thick} voxels, {shift} off the lattice: {near}, {far}");
            if thick < 2.0 {
                assert!(near > 0.49 && far < 0.51, "{what}");
            } else {
                assert!(near > 0.98 && far == 0.0, "{what}");
            }
        }
    }
}

/// A stroke along a wall leaves its far side as it was to the bit. The path
/// from the last stamp and the stamp at its end each reach through, and each
/// asks for itself: one stamp by itself is its own path, so only a stroke
/// says it of the second.
#[test]
fn a_stroke_along_a_wall_leaves_its_far_side_as_it_was() {
    for thick in [2.0_f32, 8.0] {
        let half = thick * 0.5 * VOXEL;
        let wall = move |at: Vec3| slab(at, Vec3::new(9.0, 9.0, half));
        let stamps: Vec<Stamp> = (0..11)
            .map(|step| on(Vec3::new(step as f32 * 0.6 - 3.0, 0.0, half), Vec3::Z))
            .collect();
        for touch in TOUCHES {
            let paint = |voxel: IVec3| touch.under(if voxel.x % 4 < 2 { RED } else { GREEN });
            let mut volume = solid(VOXEL, touch == Touch::Varnish, wall, paint);
            let before = paint_of(&volume);
            touch.stroke(&mut volume, 5.0, &stamps, Symmetry::OFF);
            let mut near = 0;
            for ((voxel, was), (_, is)) in before.iter().zip(paint_of(&volume)) {
                if *was != is {
                    assert!(voxel.z >= 0, "{touch:?}, {thick} voxels: the far side at {voxel}");
                    near += 1;
                }
            }
            // Nothing stands up on a flat for a drybrush to catch.
            let flat = touch == Touch::Drybrush && thick > 2.0;
            assert!(near > 100 || flat, "{touch:?}, {thick} voxels: {near} of the near side");
        }
    }
}

/// A pen that leans paints the side of an edge and the wall of a groove that
/// it leans away from as an upright one does: what takes paint is asked of
/// the surface the stamp is on, and not of where the pen points. The side it
/// leans toward was never refused any.
#[test]
fn a_leaned_pen_paints_round_an_edge_as_an_upright_one() {
    let groove =
        |at: Vec3| at.y.max(-(at.x.abs() - 1.2).max(-2.0 - at.y)).max(slab(at, Vec3::splat(9.0)));
    let cube = |at: Vec3| slab(at, Vec3::splat(6.0));
    let stroke = |at: Vec3, normal: Vec3, along: Vec3, lean: Vec3| -> Vec<Stamp> {
        (0..9).map(|step| on(at + along * (step as f32 - 4.0) * 0.5, normal).leaned(lean)).collect()
    };
    let laid = |lean: f32| {
        let mut edge = solid(VOXEL, false, cube, |_| BARE);
        let stamps = stroke(Vec3::new(5.0, 0.0, 6.0), Vec3::Z, Vec3::Y, Vec3::X * lean);
        Touch::Loaded.stroke(&mut edge, 3.0, &stamps, Symmetry::OFF);
        let mut cut = solid(VOXEL, false, groove, |_| BARE);
        let stamps = stroke(Vec3::Y * -2.0, Vec3::Y, Vec3::Z, Vec3::X * lean);
        Touch::Loaded.stroke(&mut cut, 3.0, &stamps, Symmetry::OFF);
        // The wall whose way out is against the lean.
        let against = -lean.signum();
        let wall = covered(&cut, |at, normal| {
            normal.x * against > 0.9 && at.x.abs() < 2.0 && at.z.abs() < 1.5
        });
        let side = covered(&edge, |at, normal| {
            normal.x > 0.9 && at.z > 4.0 && at.z < 5.7 && at.y.abs() < 1.5
        });
        [side.0, wall.0]
    };
    let upright = laid(0.0);
    assert!(upright.iter().all(|share| *share > 0.6), "{upright:?}");
    for degrees in [10.0_f32, 30.0, 49.0] {
        // Away from the cube's side; and each way in the groove.
        let away = laid(-degrees.to_radians());
        let toward = laid(degrees.to_radians());
        assert!(away[0] > upright[0] - 0.01, "{degrees}: the cube's side {away:?} of {upright:?}");
        for wall in [away[1], toward[1]] {
            assert!(wall > upright[1] - 0.01, "{degrees}: the groove's wall {wall} of {upright:?}");
        }
    }
}

/// One dab on the flank of a small bump, a rivet or a wart, paints all of it
/// that is in sight of the ground it stands on, its far flank too.
#[test]
fn a_dab_on_the_flank_of_a_small_bump_covers_it() {
    let bump = |at: Vec3| slab(at + Vec3::Z * 3.0, Vec3::new(9.0, 9.0, 3.0)).min(at.length() - 1.0);
    for out in [0.0_f32, 0.7, 0.85, 0.95] {
        let normal = Vec3::new(out, 0.0, (1.0 - out * out).sqrt());
        let mut volume = solid(0.25, false, bump, |_| BARE);
        Touch::Loaded.stroke(&mut volume, 3.0, &[on(normal, normal)], Symmetry::OFF);
        let (_, least) =
            covered(&volume, |at, facing| at.z > 0.3 && at.length() < 1.3 && facing.z > 0.05);
        assert!(least > 0.4, "pressed {out} of the way out: {least}");
    }
}

/// Smooth asks which side it is on as a touch that lays paint does: set down
/// on one flank of a bump painted in two halves, it blends the far one too.
#[test]
fn a_dab_of_smooth_on_the_flank_of_a_small_bump_blends_all_of_it() {
    let bump = |at: Vec3| slab(at + Vec3::Z * 3.0, Vec3::new(9.0, 9.0, 3.0)).min(at.length() - 1.0);
    let halves = |voxel: IVec3| if voxel.x < 0 { BLUE } else { RED };
    let normal = Vec3::new(0.85, 0.0, (1.0 - 0.85_f32 * 0.85).sqrt());
    let mut volume = solid(0.25, false, bump, halves);
    Touch::Smooth.stroke(&mut volume, 3.0, &[on(normal, normal)], Symmetry::OFF);
    let far: Vec<Rgba> = drawn(&volume)
        .into_iter()
        .filter(|(at, facing, _)| at.x < -0.4 && at.z > 0.3 && at.length() < 1.3 && facing.z > 0.05)
        .map(|(_, _, rgba)| rgba)
        .collect();
    assert!(far.len() > 10, "{} vertices", far.len());
    assert!(far.iter().all(|rgba| rgba[0] > BLUE[0] + 20), "a flank left as it was: {far:?}");
}

/// A stroke along the rim of a wall, on its middle or off it by as little as
/// the hand strays, paints the face it is nearer as it does from the middle.
#[test]
fn a_stroke_along_a_rim_paints_the_face_it_is_nearer() {
    for (thick, radius) in [(5.0_f32, 3.0_f32), (8.0, 3.0), (12.0, 6.0)] {
        let half = thick * 0.5 * 0.25;
        let wall = move |at: Vec3| slab(at, Vec3::new(half, 9.0, 6.0));
        let bare = solid(0.25, false, wall, |_| BARE);
        // How much the face at `side` has a third of a radius down.
        let laid = |off: f32, side: f32| {
            let mut volume = bare.duplicated(IVec3::ZERO);
            let stamps: Vec<Stamp> =
                (0..7).map(|step| on(Vec3::new(off, step as f32 - 3.0, 6.0), Vec3::Z)).collect();
            Touch::Loaded.stroke(&mut volume, radius, &stamps, Symmetry::OFF);
            let down = 6.0 - radius / 3.0;
            covered(&volume, |at, normal| {
                normal.x * side > 0.9 && (at.z - down).abs() < 0.3 && at.y.abs() < 2.0
            })
            .0
        };
        for side in [-1.0, 1.0] {
            let middle = laid(0.0, side);
            assert!(middle > 0.7, "a wall of {thick} voxels: {middle} from the middle");
            for step in 1..=8 {
                let off = side * half * step as f32 / 9.0;
                let near = laid(off, side);
                assert!(
                    near > middle - 0.02,
                    "a wall of {thick} voxels, {off} mm off its middle: {near} of {middle}"
                );
            }
        }
    }
}

/// Which way the side a stamp is on faces is never taken from the far side
/// of a form, however much smaller than the brush it is and wherever on it
/// the stamp is, a slanted fin on a floor among them.
#[test]
fn the_far_side_has_no_say_in_which_side_it_is() {
    let turned = |facing: Vec3, at: Vec3, volume: &Volume| {
        on_its_side(volume, &on(at, facing), 6.0).surface.footprint.dot(facing.normalize())
    };
    let ball = solid(VOXEL, false, |at| at.length() - 2.0, |_| BARE);
    for way in [Vec3::X, Vec3::NEG_Y, Vec3::new(1.0, 2.0, -0.7), Vec3::new(-0.3, 0.1, 0.9)] {
        let way = way.normalize();
        assert!(turned(way, way * 2.0, &ball) > 0.99, "{way}");
    }
    for degrees in [90.0_f32, 70.0, 50.0] {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let (up, out) = (Vec3::new(cos, sin, 0.0), Vec3::new(sin, -cos, 0.0));
        let fin = move |at: Vec3| {
            slab(Vec3::new(at.dot(out), at.dot(up) - 2.0, at.z), Vec3::new(0.5, 2.0, 3.0))
                .min(slab(at + Vec3::Y * 3.0, Vec3::new(9.0, 3.0, 9.0)))
        };
        for face in [out, -out] {
            let mut volume = solid(VOXEL, false, fin, |_| BARE);
            let at = up * 2.5 + face * 0.5;
            Touch::Loaded.stroke(&mut volume, 6.0, &[on(at, face)], Symmetry::OFF);
            let (far, _) = covered(&volume, |at, normal| {
                normal.dot(face) < -0.95 && at.dot(up) > 1.5 && at.dot(up) < 3.5
            });
            assert!(far < 0.01, "a fin at {degrees} pressed on {face}: {far} of its far side");
        }
    }
}

/// Each image of a mirrored stamp asks for its own side: a ball either side
/// of the plane, each pressed on its outer side, keeps its inner one; and a
/// wall that stands on the plane is painted on both its faces, one by each.
#[test]
fn each_mirror_image_asks_for_its_own_side() {
    let balls = |at: Vec3| (Vec3::new(at.x.abs() - 4.0, at.y, at.z)).length() - 2.0;
    for touch in TOUCHES {
        let paint = |voxel: IVec3| touch.under(if voxel.y < 0 { RED } else { GREEN });
        let mut volume = solid(VOXEL, touch == Touch::Varnish, balls, paint);
        let before = paint_of(&volume);
        touch.stroke(&mut volume, 3.9, &[on(Vec3::X * 6.0, Vec3::X)], Symmetry::X);
        let mut outer = [0; 2];
        for ((voxel, was), (_, is)) in before.iter().zip(paint_of(&volume)) {
            if *was == is {
                continue;
            }
            assert!(voxel.x.abs() >= 8, "{touch:?}: an inner side changed at {voxel}");
            outer[usize::from(voxel.x > 0)] += 1;
        }
        assert!(outer[0] > 10 && outer[1] > 10, "{touch:?}: {outer:?}");
    }
    let wall = |at: Vec3| slab(at, Vec3::new(1.0, 8.0, 8.0));
    let mut volume = solid(VOXEL, false, wall, |_| BARE);
    Touch::Loaded.stroke(&mut volume, 4.0, &[on(Vec3::X, Vec3::X)], Symmetry::X);
    let faces = [-2, 2].map(|x| volume.paint().at(IVec3::new(x, 0, 0))[3]);
    assert_eq!(faces, [255, 255]);
}

/// The slope an edit of the paint is handed is the slope of the field, to
/// the bit, at every voxel, those on the border of a brick as well.
#[test]
fn the_slope_an_edit_is_handed_is_the_fields() {
    let mut volume =
        solid(0.25, false, |at| (at - Vec3::new(0.3, 0.1, 0.7)).length() - 9.0, |_| BARE);
    let was = volume.duplicated(IVec3::ZERO);
    let mut visits: Vec<Visit<usize>> = visits_of(IVec3::splat(-48), IVec3::splat(48))
        .map(|Visit { coord, lo, hi, .. }| Visit { coord, lo, hi, state: 0 })
        .collect();
    volume.edit_paint_by_slope(&mut visits, |asked, voxel, _, _, held, _, _, slope| {
        assert_eq!(slope.read(), slope_at(&was, voxel), "{voxel}");
        *asked += 1;
        held
    });
    assert!(visits.iter().map(|visit| visit.state).sum::<usize>() > 10_000);
}

proptest! {
    /// What is said of many slopes at once is so of each, and what is said without a
    /// length is what the rule says.
    #[test]
    fn a_side_says_of_many_slopes_what_it_says_of_each(
        ways in prop::array::uniform2(prop::array::uniform3(float_in(-1.0..=1.0))),
        ends in prop::array::uniform2(prop::array::uniform3(float_in(-3.0..=3.0))),
        wide in float_in(0.0..=1.0),
        at in prop::array::uniform3(float_in(0.0..=1.0)),
    ) {
        let [point, footprint] = ways.map(|way| Vec3::from(way).normalize_or(Vec3::Z));
        let side = Side { point, footprint };
        let [one, other] = ends.map(Vec3::from);
        let other = one.lerp(other, wide);
        let (lo, hi) = (one.min(other), one.max(other));
        let slope = lo + (hi - lo) * Vec3::from(at);
        prop_assert_eq!(side.takes_all_of(slope), side.takes(slope) >= 1.0);
        prop_assert!(!side.takes_all(lo, hi) || side.takes(slope) >= 1.0, "{}", slope);
    }

    /// More turned away never takes more; toward the stamp or side on takes
    /// all; past the end of the fade takes none; and a small turn is a small
    /// change, at any length of slope.
    #[test]
    fn it_fades_with_the_angle(
        degrees in float_in(0.0..=180.0), more in float_in(0.0..=1.0), length in float_in(0.5..=3.0),
    ) {
        let at = |degrees: f32| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            takes(Vec3::new(sin, 0.0, cos) * length, Vec3::Z)
        };
        let (here, there) = (at(degrees), at((degrees + more).min(180.0)));
        prop_assert!(there <= here + 1e-4);
        prop_assert!(here - there <= more * 0.2 + 1e-3, "{here} to {there} in {more} degrees");
        prop_assert!(degrees >= 89.99 || here == 1.0);
        prop_assert!(degrees <= 96.0 || here == 0.0);
    }

    /// A voxel with next to no slope, in the middle of a thin wall, is
    /// painted whichever way rounding turns it.
    #[test]
    fn a_voxel_that_faces_no_way_is_painted(
        slope in prop::array::uniform3(float_in(-1e-4..=1e-4)),
    ) {
        prop_assert!(takes(Vec3::from(slope), Vec3::Z) > 0.99);
        prop_assert_eq!(takes(Vec3::NEG_Z, Vec3::ZERO), 1.0);
    }
}
