// SPDX-License-Identifier: AGPL-3.0-only

//! GPU resources for HaniSculpt: the mesh buffer pool and the sculpt
//! renderer.
//!
//! Nothing here depends on a UI toolkit. The renderer takes a device, a queue
//! and a target format, and draws into whatever texture view it is handed, so
//! the Iced specific glue stays in `hani-app`.

// The renderer says nothing on standard output or standard error, and keeps
// no `dbg!` (issue 532). A test prints as it likes (`allow-print-in-tests`
// in `clippy.toml`); anything else that prints on purpose, such as the skip
// in `testing.rs`, carries an `expect` with its reason.
#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]
// A moment less a length of time can stop the program (issue 309).
#![deny(clippy::unchecked_time_subtraction)]

// A metallic paint's flakes, the shader's hash in Rust. See `flakes.rs`.
pub mod flakes;
pub mod frustum;
// Lights that can be set, and the surfaces they light. See `lights.rs`.
pub mod lights;
pub mod matcap;
pub mod mesh_pool;
pub mod overlay;
// Reference pictures behind the sculpt.
pub mod reference;
pub mod renderer;
// The Lighting block's presets, and a light's two angles. See `rigs.rs`.
pub mod rigs;
// The sculpt shader with the constants it shares with the Rust.
mod shaders;
pub mod spread;
// The way of the pool's meshes to the card. See `staging.rs`.
mod staging;
// A device for a test, one at a time in a process: for this crate's tests
// and, behind the `test-support` feature, the application's (issue 493).
#[cfg(any(test, feature = "test-support"))]
pub mod testing;
// A boolean row tinted by what it does. See `tint.rs`.
pub mod thumbnail;
pub mod tint;
// What the shaders are told is what they read. See `uniform_tests.rs`.
#[cfg(test)]
mod uniform_tests;

pub use frustum::Frustum;
pub use lights::{Light, LightBlock, MAX_LIGHTS, Material, Rig, Surface};
pub use mesh_pool::{
    INDEX_CAPACITY, MAX_BUFFERS, MaskPolarity, MeshPool, NodeId, PoolStats, SlotKey, THE_ONLY_BODY,
    TOTAL_INDEX_CAPACITY, TOTAL_VERTEX_CAPACITY, VERTEX_CAPACITY,
};
pub use overlay::{OverlayBatch, OverlayRenderer, OverlayVertex};
pub use reference::{
    MOST_PIXELS_ACROSS, REFERENCE_SLOTS, ReferencePicture, ReferenceQuad, ReferenceRenderer,
};
pub use renderer::{PixelRect, SculptRenderer, Uniforms};
pub use thumbnail::{THUMBNAIL_BACKGROUND, THUMBNAIL_SIZE, ThumbnailAtlas, background_texel};
