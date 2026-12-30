// SPDX-License-Identifier: AGPL-3.0-only

//! Paint: the colour a sculpt is painted in, kept per body in layers of
//! RGBA beside its field ([`field`], [`layers`]), with what a brush, a fill,
//! a decal and a spray do to it in the modules below.
//!
//! What this module itself holds is what they share: a paint's [`Finish`],
//! and [`linear`] and [`srgb`], the conversions between the bytes a colour
//! is kept in and the light it is shaded and exported in.

#[cfg(test)]
mod background_finish_tests;
#[cfg(test)]
mod background_order_tests;
#[cfg(test)]
mod background_tests;
pub mod bake;
pub mod ball;
pub mod carry;
pub mod catch;
pub mod coats;
pub mod decal;
#[cfg(test)]
mod decal_slot_tests;
pub mod decal_slots;
pub(crate) mod drift;
pub(crate) mod far_field;
pub mod field;
pub mod file;
pub mod fill;
pub mod finish;
pub mod flatten;
pub mod growth;
#[cfg(test)]
mod growth_tests;
pub(crate) mod joined;
#[cfg(test)]
mod joined_tests;
pub mod layer_file;
#[cfg(test)]
mod layer_tests;
pub mod layers;
#[cfg(test)]
mod mask_share_tests;
pub(crate) mod mirror;
#[cfg(test)]
mod mirror_tests;
pub mod occlusion;
#[cfg(test)]
mod properties;
pub mod smooth;
pub mod spray;
pub mod stroke;
mod varnish;

/// How glossy a paint is. A varnish layer's finish is drawn and exported
/// (`paint/layers.rs`, stage 6 of `docs/PAINT-RACK.md`). Where the stack's layers meet, the surface's
/// finish is a blend of these, as amounts: [`finish::FinishAmounts`].
///
/// Each is a surface in the viewport's one shading model
/// (`hani_gpu::lights`): a roughness and a metalness, by
/// [`Finish::roughness_and_metal`]. Metallic is a miniature paint's metal,
/// fine flakes in a medium, so fairly rough and grainy; Chrome is the rare
/// true chrome, nearly a mirror.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Finish {
    #[default]
    Matte,
    Satin,
    Gloss,
    Metallic,
    /// Added on 2026-11-27, after the others, so that every byte written
    /// before it still means what it meant: its byte is 4 and its code 5.
    Chrome,
}

impl Finish {
    pub const ALL: [Finish; 5] =
        [Finish::Matte, Finish::Satin, Finish::Gloss, Finish::Metallic, Finish::Chrome];

    pub fn label(self) -> &'static str {
        match self {
            Finish::Matte => "Matte",
            Finish::Satin => "Satin",
            Finish::Gloss => "Gloss",
            Finish::Metallic => "Metallic",
            Finish::Chrome => "Chrome",
        }
    }

    /// Whether it is a metal: its colour is what it reflects, and nothing
    /// of it is diffuse.
    pub fn is_metal(self) -> bool {
        self.roughness_and_metal().1 >= 0.5
    }

    fn byte(self) -> u8 {
        self as u8
    }

    /// Its code in a varnish layer and on a vertex: one more than its byte,
    /// so that nought is no finish at all.
    pub fn code(self) -> u8 {
        self.byte() + 1
    }

    pub fn from_code(code: u8) -> Option<Self> {
        code.checked_sub(1).and_then(Self::from_byte)
    }

    /// The finish a voxel of a Varnish layer holds, `None` where it holds
    /// none: the one reader of it (`paint/varnish.rs`). What of another has
    /// gathered over it is not seen.
    pub fn held(rgba: field::Rgba) -> Option<Self> {
        varnish::Varnished::read(rgba).map(|held| held.finish)
    }

    /// A voxel of a Varnish layer holding this finish at `coverage` and
    /// nothing gathered over it, bare at none. [`Finish::held`] reads it
    /// back.
    pub(crate) fn coat(self, coverage: u8) -> field::Rgba {
        field::stored([self.code(), 0, 0, coverage])
    }

    /// How rough and how metal it looks, each 0..=1: what the viewport
    /// shades by and what an export's roughness and metal picture holds.
    /// The shader's `finish_of` is the other copy, and
    /// `hani_gpu::lights::tests` reads it to hold the two together.
    ///
    /// Metallic's roughness was 0.35 until 2026-11-27, when the viewport
    /// drew a metal by a formula of its own; under the microfacet model
    /// 0.35 read as polished, and 0.5 as a miniature paint's flake metal,
    /// judged on the contact sheet of `hani-gpu`'s offscreen tests.
    pub fn roughness_and_metal(self) -> (f32, f32) {
        match self {
            Finish::Matte => (0.9, 0.0),
            Finish::Satin => (0.5, 0.0),
            Finish::Gloss => (0.15, 0.0),
            Finish::Metallic => (0.5, 1.0),
            Finish::Chrome => (0.05, 1.0),
        }
    }

    fn from_byte(byte: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|finish| finish.byte() == byte)
    }
}

impl std::fmt::Display for Finish {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// sRGB bytes to linear light.
pub fn linear(srgb: [u8; 3]) -> [f32; 3] {
    srgb.map(|byte| {
        let c = f32::from(byte) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    })
}

/// Linear light back to sRGB bytes, for an export.
pub fn srgb(linear: [f32; 3]) -> [u8; 3] {
    linear.map(|c| {
        let c = c.clamp(0.0, 1.0);
        let encoded = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
        (encoded * 255.0).round() as u8
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_and_linear_are_each_others_inverse() {
        for byte in 0..=255u8 {
            assert_eq!(srgb(linear([byte, byte, byte])), [byte, byte, byte]);
        }
        assert_eq!(linear([0, 0, 0]), [0.0, 0.0, 0.0]);
        assert!((linear([255, 255, 255])[0] - 1.0).abs() < 1.0e-6);
        // Mid grey in sRGB is about a fifth of the light.
        assert!((linear([128, 128, 128])[0] - 0.2158).abs() < 1.0e-3);
    }
}
