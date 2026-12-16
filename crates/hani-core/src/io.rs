// SPDX-License-Identifier: AGPL-3.0-only

//! What is read from a file and written to one.
//!
//! The `.hani` project ([`project`]), the mesh readers ([`import`]) with the
//! voxeliser that turns what they read into a field ([`voxelise`]), and the
//! mesh writers ([`export`]). The engine reads and writes bytes; the file
//! pickers, the browser's storage and the paths are the application's.

pub mod export;
pub mod import;
pub mod project;
pub mod voxelise;
