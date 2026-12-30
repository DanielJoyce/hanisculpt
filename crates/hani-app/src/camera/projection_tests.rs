// SPDX-License-Identifier: AGPL-3.0-only

//! The camera under either projection (issue 416): what a sight line, a
//! size on the screen and the zoom promise, said for both.

use super::*;
use proptest::prelude::*;

/// A 40 mm ball framed, through the reference lens, either way.
fn model(orthographic: bool) -> OrbitCamera {
    let mut camera = OrbitCamera::framing(Vec3::new(3.0, -1.0, 2.0), 40.0);
    camera.set_lattice(0.25, 40.0);
    camera.set_lens(camera.lens().orthographic(orthographic));
    camera
}

const SIZE: Vec2 = Vec2::new(1280.0, 720.0);

/// A hundred zoom floors out: from here to the ceiling a sight line is
/// held to a sliver of a pixel, and nearer in to [`NEAR_PX`].
const OFF_THE_FLOOR: f32 = 100.0;

/// A distance from [`OFF_THE_FLOOR`] floors out to the ceiling, `t` of the
/// way there by ratio, so that each tenfold of distance is drawn as often.
fn off_the_floor(camera: &OrbitCamera, t: f32) -> f32 {
    let (low, high) = (camera.min_distance() * OFF_THE_FLOOR, camera.max_distance());
    (low * (high / low).powf(t)).min(high)
}

/// A camera turned `yaw`, `pitch` and `roll` round a target off the origin,
/// on a 0.05 mm lattice, through a lens of `degrees`, either way.
fn turned(yaw: f32, pitch: f32, roll: f32, degrees: f32, orthographic: bool) -> OrbitCamera {
    let mut camera = OrbitCamera {
        target: Vec3::new(5.0, -2.0, 1.0),
        yaw,
        pitch,
        roll,
        ..OrbitCamera::default()
    };
    camera.set_lattice(0.05, 40.0);
    camera.fov_y = Lens::of_degrees(degrees).fov_y;
    camera.orthographic = orthographic;
    camera
}

/// Where the sight line through `pixel` of a view `size` big is drawn, from
/// a point `along` of the way down the pick's reach: the point and the
/// pixel it lands on, and the sight line's direction and start.
fn along_the_sight_line(
    camera: &OrbitCamera,
    size: Vec2,
    pixel: Vec2,
    along: f32,
) -> (Vec3, Vec2, Vec3, Vec3) {
    let (origin, direction) =
        camera.ray(OrbitCamera::ndc_from_pixels(pixel, size), size.x / size.y);
    let point = origin + direction * along * camera.reach();
    (point, camera.pixel_of(point, size).expect("in front of the eye"), direction, origin)
}

/// How far off its pixel a point along a sight line may be drawn,
/// orthographic, from [`OFF_THE_FLOOR`] floors out: five times the worst of
/// 3,000,000 cases scanned on these draws and those of [`NEAR_PX`],
/// 0.0094 px.
const ORTHOGRAPHIC_PX: f32 = 0.05;

/// The same in perspective: over three times the worst of the same scan,
/// 0.057 px.
const PERSPECTIVE_PX: f32 = 0.2;

/// The same for either from the zoom floor to [`OFF_THE_FLOOR`] floors out,
/// where the view is a voxel or two high: twice the worst of the scan,
/// 0.94 px orthographic (0.16 px in perspective). At the target's depth,
/// about where a pick lands, the worst was 0.26 px.
const NEAR_PX: f32 = 2.0;

proptest! {
    /// The rule every pick, stamp and sketch stands on: a point anywhere
    /// along the sight line through a pixel is drawn on that pixel, for
    /// any camera from a hundred zoom floors out to the ceiling, either
    /// projection and any pixel. Orthographic, every sight line runs along
    /// the view; in perspective each runs from the eye. Within
    /// [`ORTHOGRAPHIC_PX`] or [`PERSPECTIVE_PX`].
    #[test]
    fn a_point_along_a_sight_line_lands_on_its_pixel(
        yaw in -3.1f32..3.1,
        pitch in -1.55f32..1.55,
        roll in -3.1f32..3.1,
        distance in 0.0f32..1.0,
        degrees in 10.0f32..90.0,
        orthographic: bool,
        across in 0.0f32..1.0,
        down in 0.0f32..1.0,
        along in 0.0f32..1.0,
        width in 200.0f32..2400.0,
        height in 200.0f32..1600.0,
    ) {
        let mut camera = turned(yaw, pitch, roll, degrees, orthographic);
        camera.distance = off_the_floor(&camera, distance);
        let size = Vec2::new(width, height);
        let pixel = Vec2::new(across * width, down * height);
        let (point, landed, direction, origin) = along_the_sight_line(&camera, size, pixel, along);
        let tolerance = if orthographic { ORTHOGRAPHIC_PX } else { PERSPECTIVE_PX };
        prop_assert!(
            landed.distance(pixel) < tolerance,
            "the pixel {pixel} is drawn at {landed}"
        );
        if orthographic {
            prop_assert!(direction.dot(camera.forward()) > 1.0 - 1.0e-4);
            prop_assert!(direction.dot(camera.sight(point)) > 1.0 - 1.0e-4);
        } else {
            let from_eye = (origin - camera.eye()).normalize();
            prop_assert!(from_eye.dot(direction) > 1.0 - 1.0e-3, "{from_eye} against {direction}");
        }
    }

    /// Nearer in, from the zoom floor to a hundred floors out, where a
    /// pixel is a sliver of a voxel and single precision begins to show:
    /// a point anywhere along the sight line is within [`NEAR_PX`] of its
    /// pixel, for either projection (issue 421).
    #[test]
    fn near_the_floor_a_sight_line_stays_on_its_pixel(
        yaw in -3.1f32..3.1,
        pitch in -1.55f32..1.55,
        roll in -3.1f32..3.1,
        distance in 0.0f32..1.0,
        degrees in 10.0f32..90.0,
        orthographic: bool,
        across in 0.0f32..1.0,
        down in 0.0f32..1.0,
        along in 0.0f32..1.0,
        width in 200.0f32..2400.0,
        height in 200.0f32..1600.0,
    ) {
        let mut camera = turned(yaw, pitch, roll, degrees, orthographic);
        camera.distance = camera.min_distance() * OFF_THE_FLOOR.powf(distance);
        let size = Vec2::new(width, height);
        let pixel = Vec2::new(across * width, down * height);
        let (_, landed, _, _) = along_the_sight_line(&camera, size, pixel, along);
        prop_assert!(landed.distance(pixel) < NEAR_PX, "the pixel {pixel} is drawn at {landed}");
    }
}

/// The gizmo, the brush's ring and every handle take their size from
/// `world_per_pixel`: what it says a pixel is, is what one is on the
/// screen, near and far. Orthographic, it is the same at every depth.
#[test]
fn a_pixel_is_what_world_per_pixel_says_at_any_depth() {
    for orthographic in [false, true] {
        let camera = model(orthographic);
        let at_target = camera.world_per_pixel(camera.target, SIZE.y);
        for (ahead, aside) in [(0.0, 0.0), (-30.0, 12.0), (30.0, -20.0), (-60.0, 0.0)] {
            let point = camera.target + camera.forward() * ahead + camera.right() * aside;
            let per_pixel = camera.world_per_pixel(point, SIZE.y);
            let span = camera
                .pixel_of(point + camera.right() * per_pixel * 10.0, SIZE)
                .expect("in front of the eye")
                - camera.pixel_of(point, SIZE).expect("in front of the eye");
            assert!(
                (span.length() - 10.0).abs() < 1.0e-2,
                "ten pixels at {ahead} mm ahead were {span} ({orthographic})"
            );
            if orthographic {
                assert!((per_pixel - at_target).abs() < at_target * 1.0e-5);
            }
        }
    }
}

/// The wheel's zoom keeps what is under the pointer under it in an
/// orthographic view too, at the floor as well.
#[test]
fn the_anchor_stays_under_the_pointer_orthographic() {
    for (right, up, ahead) in [(11.0, 7.0, 0.0), (-18.0, -13.0, 15.0), (6.0, -4.0, -20.0)] {
        let mut camera = model(true);
        let anchor =
            camera.target + camera.right() * right + camera.up() * up + camera.forward() * ahead;
        let before = camera.pixel_of(anchor, SIZE).expect("in front of the eye");
        for _ in 0..200 {
            camera.zoom_by_about(OrbitCamera::zoom_factor(1.0), anchor);
        }
        assert!((camera.distance - camera.min_distance()).abs() < 1.0e-6, "not at the floor");
        let after = camera.pixel_of(anchor, SIZE).expect("in front of the eye");
        assert!(before.distance(after) < 1.0e-2, "the anchor slid from {before} to {after}");
    }
}

/// Perspective off keeps the size at the target and moves nothing; back
/// on, the view is the one that was left, to the bit.
#[test]
fn the_switch_keeps_the_size_and_gives_the_view_back() {
    let mut camera = model(false);
    camera.zoom_by_about(0.4, camera.target + camera.right() * 6.0);
    camera.set_lens(Lens::of_degrees(25.0));
    let (left, matrix) = (camera, camera.view_projection(SIZE.x / SIZE.y));
    let span = |camera: &OrbitCamera| {
        camera.pixel_of(camera.target + camera.right() * 10.0, SIZE).expect("in front of the eye")
            - camera.pixel_of(camera.target, SIZE).expect("in front of the eye")
    };
    camera.set_lens(camera.lens().orthographic(true));
    assert!(camera.orthographic);
    assert_eq!((camera.target, camera.distance), (left.target, left.distance));
    assert!((span(&camera) - span(&left)).length() < 1.0e-3);
    assert!(
        camera.pixel_of(camera.target, SIZE).expect("in front of the eye").distance(SIZE * 0.5)
            < 1.0e-3
    );
    camera.set_lens(camera.lens().orthographic(false));
    let fields =
        |c: &OrbitCamera| (c.target, c.distance, c.yaw, c.pitch, c.roll, c.fov_y, c.orthographic);
    assert_eq!(fields(&camera), fields(&left));
    assert_eq!(camera.view_projection(SIZE.x / SIZE.y), matrix);
}

/// Orthographic, what stands beside the model is not cut off either: a
/// reference picture moved as far as it goes, the floor, which takes in the
/// origin whatever the model's size and place, and the gizmo's ring, which
/// is as many pixels wide from as far out as the view goes (issue 419).
#[test]
fn an_orthographic_view_holds_what_stands_beside_the_model() {
    for (target, radius) in [(Vec3::ZERO, 1.0), (Vec3::new(100.0, 5.0, -60.0), 2.0)] {
        let mut camera = OrbitCamera::framing(target, radius);
        camera.set_lattice(0.05, radius);
        camera.orthographic = true;
        for distance in [camera.min_distance(), camera.distance, camera.max_distance()] {
            camera.distance = distance;
            for yaw in [0.0, 0.8, 2.4, 4.0] {
                camera.yaw = yaw;
                let ring = camera.world_per_pixel(target, SIZE.y) * 128.0;
                let beside = [
                    Vec3::new(1000.0, 1000.0, 1000.0),
                    Vec3::new(-1000.0, -1000.0, -1000.0),
                    Vec3::new(-8.0, -radius, -8.0),
                    target + camera.forward() * ring,
                    target - camera.forward() * ring,
                ];
                for point in beside {
                    let clip = camera.view_projection(SIZE.x / SIZE.y) * point.extend(1.0);
                    let depth = clip.z / clip.w;
                    assert!((0.0..=1.0).contains(&depth), "{point} is at depth {depth}");
                }
            }
        }
    }
}

/// Orthographic, every sight line has the view's own direction, to the bit:
/// what is made of two of them is not made of their roundings.
#[test]
fn orthographic_sight_lines_have_one_direction() {
    let mut camera = turned(0.7, -0.4, 0.2, 45.0, true);
    camera.distance = camera.min_distance() * 3.0;
    for (x, y) in [(0.0, 0.0), (-1.0, 0.3), (0.9, -1.0)] {
        assert_eq!(camera.ray(Vec2::new(x, y), 1.6).1, camera.forward());
    }
}

/// Orthographic, nothing is cut by the near plane at any zoom: the box
/// holds the content all along the view, and a sight line starts in front
/// of all of it.
#[test]
fn an_orthographic_view_holds_the_content_at_any_zoom() {
    let mut camera = model(true);
    for _ in 0..400 {
        let front = camera.target - camera.forward() * camera.content_radius * 2.0;
        let back = camera.target + camera.forward() * camera.content_radius * 2.0;
        let matrix = camera.view_projection(SIZE.x / SIZE.y);
        for point in [front, camera.target, back] {
            let clip = matrix * point.extend(1.0);
            let depth = clip.z / clip.w;
            assert!((0.0..=1.0).contains(&depth), "depth {depth} at {}", camera.distance);
        }
        let (origin, _) = camera.ray(Vec2::ZERO, SIZE.x / SIZE.y);
        assert!(camera.depth(origin) < camera.depth(front));
        assert!(camera.depth(origin) + camera.reach() > camera.depth(back));
        camera.zoom_by_about(OrbitCamera::zoom_factor(1.0), camera.target);
    }
    assert!((camera.distance - camera.min_distance()).abs() < 1.0e-6);
}

/// Framed through any lens, a ball is whole in the view and fills a good
/// part of it, and orthographic as much of it at every angle: by the sine
/// it was 80% at 45 degrees and 61% at 90 (issue 420).
#[test]
fn a_framed_ball_fills_the_view_at_any_field_of_view() {
    for degrees in [10.0, 45.0, 90.0] {
        for orthographic in [false, true] {
            let lens = Lens::of_degrees(degrees).orthographic(orthographic);
            let camera = OrbitCamera::framing_through(Vec3::new(3.0, -1.0, 2.0), 40.0, lens);
            // The ball's rim as it is seen, over the view's edge.
            let across = if orthographic {
                40.0 / camera.half_height()
            } else {
                let rim = (40.0 / camera.distance).asin().tan();
                rim / (camera.fov_y * 0.5).tan()
            };
            let case = format!("{degrees} degrees, orthographic {orthographic}: {across}");
            assert!((0.7..0.95).contains(&across), "{case}");
            assert!(!orthographic || (across - 1.0 / 1.15).abs() < 1.0e-4, "{case}");
        }
    }
}

/// The zoom's floor and ceiling are the distances they are at the widest
/// field of view, either way: the target is in the view at both, and the
/// way back from each is open.
#[test]
fn the_zooms_ends_hold_at_ninety_degrees() {
    for orthographic in [false, true] {
        let mut camera = model(orthographic);
        camera.set_lens(Lens::of_degrees(90.0).orthographic(orthographic));
        for (notch, end) in [(3.0, camera.min_distance()), (-3.0, camera.max_distance())] {
            for _ in 0..200 {
                camera.zoom_by_about(OrbitCamera::zoom_factor(notch), camera.target);
            }
            let off = (camera.distance / end - 1.0).abs();
            assert!(off < 1.0e-5, "{} and not {end}, orthographic {orthographic}", camera.distance);
            let clip = camera.view_projection(SIZE.x / SIZE.y) * camera.target.extend(1.0);
            assert!((0.0..=1.0).contains(&(clip.z / clip.w)), "the target is clipped at {end}");
            camera.zoom_by_about(OrbitCamera::zoom_factor(-notch), camera.target);
            assert!((camera.distance / end - 1.0).abs() > 0.1, "stuck at {end}");
        }
    }
}
