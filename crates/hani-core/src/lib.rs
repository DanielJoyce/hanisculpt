// SPDX-License-Identifier: AGPL-3.0-only

//! HaniSculpt engine: sparse brick volume, brushes and meshing.
//!
//! This crate has no UI, windowing or GPU dependencies and must keep it that
//! way. Everything about how the application looks or reads input lives in
//! `hani-app`, which is what keeps the shell choice reversible.
//!
//! # Shape of the sculpt loop
//!
//! 1. [`raycast()`] sphere traces the field to find the point under the cursor.
//! 2. [`Stroke::advance`] walks from the last stamp to that point, so a fast
//!    drag lays a continuous line rather than a dotted one.
//! 3. [`Brush::apply_symmetric`] resolves the bricks each stamp's box touches,
//!    allocates the missing ones and edits their voxels.
//! 4. The edit marks those bricks and their apron neighbours dirty, and
//!    snapshots their prior contents for undo on first touch.
//! 5. The caller meshes only the dirty bricks, with [`Volume::mesh_drawn`] to draw
//!    them and [`Volume::mesh_brick`] to export them.
//!
//! Every step is proportional to what the brush touched and not to the size of
//! the model. That is the property the whole design exists to protect.

// The engine says nothing on standard output or standard error, and keeps
// no `dbg!`: what a person should be told is returned as a value for the
// application to word (issue 532). A test prints as it likes
// (`allow-print-in-tests` in `clippy.toml`); anything else that prints on
// purpose carries an `expect` with its reason.
#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]
// A moment less a length of time can stop the program (issue 309).
#![deny(clippy::unchecked_time_subtraction)]

pub mod apron;
pub mod body;
pub mod brick;
pub mod brush;
// How many worker threads this machine's work wants. See `calibrate.rs`.
pub mod calibrate;
pub mod cavity;
// Boolean groups. See `combine.rs`.
pub mod combine;
// Cutting a body: by a plane, a drawn cutter, a disc, into loose parts, into
// two that fit. See `cut.rs`.
pub mod cut;
pub mod cut_text;
// A boolean result drawn in its rows' paint. See `result_paint.rs`.
pub mod deform;
pub mod extract;
pub mod form;
// Which bricks of a boolean result are drawn with a row's mesh. See
// `handed_on.rs`.
mod handed_on;
pub use handed_on::HandedOn;
mod result_paint;
// The project file, the mesh readers and the mesh writers. See `io.rs`.
pub mod io;
pub mod mask;
pub mod merge;
pub mod mesh;
pub mod orientation;
pub mod outline;
pub mod overhang;
pub mod paint;
pub mod primitive;
pub mod progress;
pub mod pyramid;
pub mod raycast;
mod reach;
// A field rebuilt on another lattice, and only where it has surface in it.
mod rebuild;
pub mod redistance;
// Reference pictures and the floor, kept in the project file.
pub mod reference;
pub mod region;
pub mod resample;
pub mod revolve;
pub mod rotate;
pub mod shell;
pub mod signals;
pub mod similarity;
pub mod solid;
pub mod surface;
// What an operation copies, visits and marks, counted for the tests.
mod tally;
// The tests' own helpers, for this crate's tests and, behind the
// `test-support` feature, the application's (issue 195).
#[cfg(any(test, feature = "test-support"))]
pub mod testing;
pub mod transform;
pub mod undo;
pub mod volume;
pub mod written;

// A module that moved into a group keeps its old path here, so that nothing
// that names it had to change in the pull request that moved it. Issue 470
// rewrites the paths and takes these out.
pub use brush::{pattern, stroke, symmetry_frames};
pub use cut::{apart, clip, part, sever, split, sweep};
pub use io::{export, import, project, voxelise};
pub use mask::{generate, stroke as mask_stroke};

pub use apart::{Apart, Division, TakenApart, TakingApart, Undivided};
pub use apron::ApronBuffer;
pub use body::{
    Document, DropRefusal, DropTarget, GrowthGuard, MAX_BODIES, MAX_DEPTH, MAX_NODES, NoRoom, Node,
    NodeId, NodeMeta, PastCeiling, Resampled, Shortfall, Taken, drop_refusal, drop_target,
    resolve_visibility, subtree,
};
pub use brick::{
    APRON_DIM, APRON_VOXELS, BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, INSIDE, NARROW_BAND,
    OUTSIDE, Voxels,
};
pub use brush::{
    Brush, BrushDirection, BrushKind, BrushScratch, FalloffCurve, Flip, MaskOp, MirrorAxis,
    MoveStroke, Stamp, Symmetry, SymmetryFrame, lean_normal,
};
pub use clip::{ClipCounts, ClipPlane, CutAway, CutOutcome, Cutting};
pub use export::{ExportMesh, ExportedBody, MeshReport, NotExported, document_verdict};
pub use generate::{MAX_THICKNESS_VOXELS, MaskRecipe};
pub use import::{ImportError, MESH_EXTENSIONS};
pub use mask::{MaskBrick, MaskField, MaskFilter, MaskPastCeiling, MaskSlab, PROTECTED, UNMASKED};
pub use merge::{MergeOutcome, MergePlan, MergeTarget, Merged, Merging};
pub use mesh::{BrickMesh, MeshScratch, Vertex};
pub use orientation::{AxisRotation, Facing, from_print_space, resting_up, to_print_space};
pub use pattern::{MAX_SCALE_MM, MIN_SCALE_VOXELS, Pattern, PatternKind};
pub use primitive::PrimitiveKind;
pub use project::{
    Charged, MAX_NAME_BYTES, MAX_VOLUME_BYTES, Outline, ProjectError, ProjectState, Section, View,
    name_that_fits,
};
pub use pyramid::FormPyramid;
pub use raycast::{Hit, RayBody, SolidSpans, Span, raycast, raycast_with};
pub use region::FieldRegion;
pub use similarity::{Bake, Similarity};
pub use split::{NotSplit, Part, SIGNIFICANT_MM3, SplitPlan};
pub use stroke::{MAX_STAMPS_PER_EVENT, Stroke};
pub use sweep::{Cutter, Frame, Projection, Side, Sweep};
#[cfg(any(test, feature = "test-support"))]
pub use transform::warps_made_on_this_thread;
pub use undo::{
    Applied, Change, DEFAULT_HISTORY_BUDGET, DEFAULT_RECLAIM_BUDGET, Entry, History, HistoryStats,
    StrokeEdit, UndoOutcome,
};
pub use volume::{
    BrickPreview, BrickVerdict, Held, Sampler, Settled, Volume, VolumeStats, VoxelEdit,
};
