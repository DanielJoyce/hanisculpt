// SPDX-License-Identifier: AGPL-3.0-only

//! A metallic paint's flakes, in Rust: the shader's `flake_hash` and the
//! leant normal it makes of it, line for line, so that a test can hand
//! [`crate::lights::shade`] the `glint` the shader hands its own `shade`
//! at a point of the model.
//!
//! A flake is a cell of the model `size` millimetres across, by where a
//! point is on the body before it is moved or exploded, leant its own way
//! by up to [`FLAKE_TILT`]; it fades back to the smooth normal as it
//! shrinks below a pixel ([`shown`]), where it would only shimmer. The
//! leant normal is what a flake's highlight from a lamp and, since issue
//! 367, what it reflects of the sky, the ground and the room are taken
//! about.

use glam::{IVec3, Mat4, Vec3};

/// How far a flake leans from the surface it lies in: each of the three
/// parts of a lean, `-0.5..0.5`, is multiplied by this before it is added
/// to the normal. The shader's `FLAKE_TILT`.
pub const FLAKE_TILT: f32 = 0.35;

/// Three numbers `0..1` from a cell of the model: Jarzynski and Olano's
/// pcg3d ("Hash Functions for GPU Rendering", 2020), the shader's
/// `flake_hash` in wrapping arithmetic.
pub fn hash(cell: IVec3) -> Vec3 {
    let mut v =
        cell.to_array().map(|c| (c as u32).wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    let mix = |v: &mut [u32; 3]| {
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
        v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
        v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    };
    mix(&mut v);
    for part in &mut v {
        *part ^= *part >> 16;
    }
    mix(&mut v);
    Vec3::from_array(v.map(|part| (part >> 8) as f32 / 16_777_216.0))
}

/// How much of a flake `size` millimetres across is shown where one pixel
/// spans `footprint` millimetres of the model, `0..=1`: all of it at a
/// flake a pixel across or more, none at a flake a third of a pixel across
/// or less.
pub fn shown(size: f32, footprint: f32) -> f32 {
    (size * 1.5 / footprint.max(1.0e-6) - 0.5).clamp(0.0, 1.0)
}

/// The normal a metallic paint's flake at `surface` (where the point is on
/// the body, millimetres) is lit about, in view space: `normal` in view
/// space and `world` the same in the world, `view` the view matrix,
/// `flake` how much of the surface is flakes (`0..=1`) and `footprint` how
/// much of the model a pixel spans. `normal` itself, to the bit, where
/// `flake` is 0.
pub fn glint(
    normal: Vec3,
    world: Vec3,
    view: Mat4,
    surface: Vec3,
    size: f32,
    flake: f32,
    footprint: f32,
) -> Vec3 {
    let size = size.max(0.01);
    if flake <= 0.0 {
        return normal;
    }
    let lean = hash((surface / size).floor().as_ivec3()) - Vec3::splat(0.5);
    let tilted = (world + lean * FLAKE_TILT).normalize();
    let seen = view.transform_vector3(tilted).normalize();
    normal.lerp(seen, flake * shown(size, footprint)).normalize()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tilt is the shader's.
    #[test]
    fn the_tilt_is_the_shaders() {
        let line = format!("const FLAKE_TILT: f32 = {FLAKE_TILT:?};");
        assert!(include_str!("shaders/sculpt.wgsl").contains(&line), "sculpt.wgsl lacks `{line}`");
    }

    /// The hash is pcg3d's: worked by hand for the cell at the origin, whose
    /// three parts all start at 1013904223, and every part of every cell
    /// near it is in `0..1`, and neighbouring cells lean differently.
    #[test]
    fn the_hash_is_pcg3d() {
        let mut v = [1_013_904_223u32; 3];
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
        v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
        v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
        let v = v.map(|part| part ^ (part >> 16));
        let mut w = v;
        w[0] = w[0].wrapping_add(w[1].wrapping_mul(w[2]));
        w[1] = w[1].wrapping_add(w[2].wrapping_mul(w[0]));
        w[2] = w[2].wrapping_add(w[0].wrapping_mul(w[1]));
        let wanted = Vec3::from_array(w.map(|part| (part >> 8) as f32 / 16_777_216.0));
        assert_eq!(hash(IVec3::ZERO), wanted);
        let mut seen = Vec::new();
        for x in -3..3 {
            for y in -3..3 {
                let h = hash(IVec3::new(x, y, 1));
                assert!(h.cmpge(Vec3::ZERO).all() && h.cmplt(Vec3::ONE).all(), "{h}");
                seen.push(h);
            }
        }
        for pair in seen.windows(2) {
            assert!(pair[0] != pair[1]);
        }
    }

    /// A surface with no flakes, or flakes far smaller than a pixel, is lit
    /// about its own normal; a flake a pixel across or more is shown whole
    /// and leans away from it, by no more than the tilt allows.
    #[test]
    fn a_flake_leans_only_where_it_is_shown() {
        let world = Vec3::new(0.3, 0.8, 0.5).normalize();
        let view = Mat4::from_rotation_y(0.4);
        let normal = view.transform_vector3(world).normalize();
        let at = Vec3::new(1.23, -4.5, 6.7);
        assert_eq!(glint(normal, world, view, at, 0.2, 0.0, 0.01), normal);
        assert_eq!(shown(0.2, 1.0), 0.0);
        assert_eq!((shown(0.2, 0.2), shown(0.2, 0.4)), (1.0, 0.25));
        assert!(glint(normal, world, view, at, 0.2, 1.0, 1.0).abs_diff_eq(normal, 1.0e-6));
        let leant = glint(normal, world, view, at, 0.2, 1.0, 0.01);
        let angle = leant.dot(normal).clamp(-1.0, 1.0).acos().to_degrees();
        assert!(angle > 0.1 && angle < 20.0, "{angle} degrees");
    }
}
