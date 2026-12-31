// SPDX-License-Identifier: AGPL-3.0-only

//! The sculpt shader's source: the constants it shares with the Rust, and
//! then `shaders/sculpt.wgsl` (issue 463).
//!
//! The shading model is in WGSL and in Rust ([`crate::lights::shade`]), and
//! its numbers are the Rust's alone: [`constants`] writes each as a WGSL
//! `const`. One that the shader declared again would not compile, and one it
//! names that is not written here would not either. A number only the shader
//! has stays in the shader.
//!
//! The formulas are still in both, and the offscreen tests that call
//! `assert_is_the_twin` run the two against each other.

use glam::Vec3;
use hani_core::paint::Finish;
use hani_core::signals::CAVITY_RANGE;

use crate::{MAX_LIGHTS, flakes, lights, matcap};

/// Every constant the shader takes from the Rust, on one line and with no end
/// to it: what stands in front of the shader's first line, so that a line of
/// the file is that line in what a compiler says of it.
fn constants() -> String {
    let mut block = format!("const MAX_LIGHTS: u32 = {MAX_LIGHTS}u; ");
    // `{:?}` writes the fewest digits that read back as the same number.
    for (name, value) in [
        ("PI", std::f32::consts::PI),
        ("MATCAP_BASE_LUMA", matcap::BASE_LUMA),
        ("PAINT_EXPOSURE", lights::PAINT_EXPOSURE),
        ("LIGHT_SIZE", lights::LIGHT_SIZE),
        ("HORIZON", lights::HORIZON),
        ("THIN_GLOW", lights::THIN_GLOW),
        ("ROOM", lights::ROOM),
        ("CLEAR_COAT_F0", lights::CLEAR_COAT_F0),
        ("RIM_POWER", matcap::RIM_POWER),
        ("FLAKE_TILT", flakes::FLAKE_TILT),
        ("METALLIC_ROUGHNESS", Finish::Metallic.roughness_and_metal().0),
        ("CHROME_ROUGHNESS", Finish::Chrome.roughness_and_metal().0),
        ("CAVITY_RANGE", CAVITY_RANGE),
    ] {
        block += &format!("const {name}: f32 = {value:?}; ");
    }
    let Vec3 { x, y, z } = lights::LUMA;
    block + &format!("const LUMA: vec3<f32> = vec3<f32>({x:?}, {y:?}, {z:?}); ")
}

/// The sculpt shader, as it is compiled.
pub(crate) fn sculpt() -> String {
    constants() + include_str!("shaders/sculpt.wgsl")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line of `sculpt.wgsl` is that line of what is compiled, so that a
    /// compiler's word on it can be found.
    #[test]
    fn the_constants_move_no_line_of_the_shader() {
        let (source, file) = (sculpt(), include_str!("shaders/sculpt.wgsl"));
        assert_eq!(source.lines().count(), file.lines().count());
        assert!(source.lines().skip(1).eq(file.lines().skip(1)));
    }

    /// No constant is handed over that the shader does not read, where a
    /// change to it in Rust would look as if it changed the picture.
    #[test]
    fn the_shader_reads_every_constant_it_is_handed() {
        let code: String = include_str!("shaders/sculpt.wgsl")
            .lines()
            .map(|line| line.split_once("//").map_or(line, |(code, _)| code).to_string() + "\n")
            .collect();
        let read: Vec<_> = code.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').collect();
        let block = constants();
        let handed = block.split("const ").skip(1).filter_map(|one| one.split_once(':'));
        let unread: Vec<_> = handed.map(|(name, _)| name).filter(|n| !read.contains(n)).collect();
        assert!(unread.is_empty(), "the shader never reads {unread:?}");
    }
}
