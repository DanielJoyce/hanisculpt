// SPDX-License-Identifier: AGPL-3.0-only

//! The camera under either projection (issue 416): what a sight line, a
//! size on the screen and the zoom promise, said for both.

use super::*;
use proptest::prelude::*;

/// Where a world point lands, in pixels of a view `size` big.
fn to_pixels(camera: &OrbitCamera, size: Vec2, point: Vec3) -> Vec2 {
    let clip = camera.view_projection(size.x / size.y) * point.extend(1.0);
    let ndc = Vec2::new(clip.x / clip.w, clip.y / clip.w);
    Vec2::new((ndc.x + 1.0) * 0.5 * size.x, (1.0 - ndc.y) * 0.5 * size.y)
}

/// A 40 mm ball framed, through the reference lens, either way.
fn model(orthographic: bool) -> OrbitCamera {
    let mut camera = OrbitCamera::framing(Vec3::new(3.0, -1.0, 2.0), 40.0);
    camera.set_lattice(0.25, 40.0);
    camera.set_lens(camera.lens().orthographic(orthographic));
    camera
}

const SIZE: Vec2 = Vec2::new(1280.0, 720.0);

/// A hundred zoom floors out: from here to the ceiling a sight line is
/// judged in pixels, and nearer in, in voxels (see
/// `near_the_floor_a_sight_line_is_off_by_a_sliver_of_a_voxel`).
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
    (point, to_pixels(camera, size, point), direction, origin)
}

/// How far off its pixel a point along a sight line may be drawn,
/// orthographic, from [`OFF_THE_FLOOR`] floors out: six times the worst of
/// 2,000,000 cases scanned on these draws, 0.0085 px (round two of pull
/// request 417).
const ORTHOGRAPHIC_PX: f32 = 0.05;

/// The same in perspective: half as much again as the worst of the same
/// scan, 0.203 px, where it was 0.5 px with the floor in.
const PERSPECTIVE_PX: f32 = 0.3;

/// How far off its pixel, in voxels, the point at the target's depth may
/// be drawn from the zoom floor to [`OFF_THE_FLOOR`] floors out: three
/// times the worst of 2,000,000 cases scanned, 0.068 voxels in
/// perspective (0.0009 orthographic).
const NEAR_VOXELS: f32 = 0.2;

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

    /// Nearer in, from the zoom floor to a hundred floors out, single
    /// precision gives way in pixels: at the floor the view is under two
    /// voxels high, and a point far down the reach is drawn up to about
    /// three pixels off its pixel, made unprojecting the ray through the
    /// inverse of the whole matrix (`OrbitCamera::ray`), as on main. Where
    /// a pick or a stamp lands, at about the target's depth, a pixel is a
    /// sliver of a voxel, so it is judged there in voxels: the point of the
    /// sight line at the target's depth is drawn within [`NEAR_VOXELS`] of
    /// a voxel of its pixel, for either projection.
    #[test]
    fn near_the_floor_a_sight_line_is_off_by_a_sliver_of_a_voxel(
        yaw in -3.1f32..3.1,
        pitch in -1.55f32..1.55,
        roll in -3.1f32..3.1,
        distance in 0.0f32..1.0,
        degrees in 10.0f32..90.0,
        orthographic: bool,
        across in 0.0f32..1.0,
        down in 0.0f32..1.0,
        width in 200.0f32..2400.0,
        height in 200.0f32..1600.0,
    ) {
        let mut camera = turned(yaw, pitch, roll, degrees, orthographic);
        camera.distance = camera.min_distance() * OFF_THE_FLOOR.powf(distance);
        let size = Vec2::new(width, height);
        let pixel = Vec2::new(across * width, down * height);
        let (origin, direction) =
            camera.ray(OrbitCamera::ndc_from_pixels(pixel, size), width / height);
        let reach = (camera.distance - camera.depth(origin)) / direction.dot(camera.forward());
        let point = origin + direction * reach;
        let landed = to_pixels(&camera, size, point);
        let voxels =
            landed.distance(pixel) * camera.world_per_pixel(point, height) / camera.voxel_size;
        prop_assert!(voxels < NEAR_VOXELS, "the pixel {pixel} is drawn at {landed}, {voxels} voxels off");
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
            let span = to_pixels(&camera, SIZE, point + camera.right() * per_pixel * 10.0)
                - to_pixels(&camera, SIZE, point);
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
        let before = to_pixels(&camera, SIZE, anchor);
        for _ in 0..200 {
            camera.zoom_by_about(OrbitCamera::zoom_factor(1.0), anchor);
        }
        assert!((camera.distance - camera.min_distance()).abs() < 1.0e-6, "not at the floor");
        let after = to_pixels(&camera, SIZE, anchor);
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
        to_pixels(camera, SIZE, camera.target + camera.right() * 10.0)
            - to_pixels(camera, SIZE, camera.target)
    };
    camera.set_lens(camera.lens().orthographic(true));
    assert!(camera.orthographic);
    assert_eq!((camera.target, camera.distance), (left.target, left.distance));
    assert!((span(&camera) - span(&left)).length() < 1.0e-3);
    assert!(to_pixels(&camera, SIZE, camera.target).distance(SIZE * 0.5) < 1.0e-3);
    camera.set_lens(camera.lens().orthographic(false));
    let fields =
        |c: &OrbitCamera| (c.target, c.distance, c.yaw, c.pitch, c.roll, c.fov_y, c.orthographic);
    assert_eq!(fields(&camera), fields(&left));
    assert_eq!(camera.view_projection(SIZE.x / SIZE.y), matrix);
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
