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

proptest! {
    /// The rule every pick, stamp and sketch stands on: a point anywhere
    /// along the sight line through a pixel is drawn on that pixel, for
    /// any camera, either projection and any pixel. Orthographic, every
    /// sight line runs along the view; in perspective each runs from the
    /// eye. Within half a pixel: at the zoom floor through a narrow lens
    /// the perspective's depth range is wide enough that unprojecting the
    /// near plane in single precision is a fifth of a pixel out (found by
    /// this test, at 10 degrees and 0.05 mm).
    #[test]
    fn a_point_along_a_sight_line_lands_on_its_pixel(
        yaw in -3.1f32..3.1,
        pitch in -1.55f32..1.55,
        roll in -3.1f32..3.1,
        distance in 0.05f32..600.0,
        degrees in 10.0f32..90.0,
        orthographic: bool,
        across in 0.0f32..1.0,
        down in 0.0f32..1.0,
        along in 0.0f32..1.0,
        width in 200.0f32..2400.0,
        height in 200.0f32..1600.0,
    ) {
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
        camera.distance = distance.clamp(camera.min_distance(), camera.max_distance());
        let size = Vec2::new(width, height);
        let pixel = Vec2::new(across * width, down * height);
        let (origin, direction) =
            camera.ray(OrbitCamera::ndc_from_pixels(pixel, size), width / height);
        let point = origin + direction * along * camera.reach();
        let landed = to_pixels(&camera, size, point);
        prop_assert!(
            landed.distance(pixel) < 0.5,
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
