// SPDX-License-Identifier: AGPL-3.0-only

//! The simple operations a brush is made of, and the brushes, each as a case
//! that is timed and counted (issue 934).
//!
//! One list, read twice. `benches/operations.rs` times each case with
//! Criterion, which keeps what it measured and says what got slower. The test
//! below holds what each **counts** (`tally.rs`): voxels visited, bytes copied
//! and bricks marked come out the same on any machine, so an operation that
//! begins to touch more of a body fails on a pull request, where a time could
//! not.
//!
//! What is **worked out** between the copy and the write is not counted: the
//! search for paint to carry, a blur, which side of a model a mask is on, a
//! mesh. Done twice, each shows in the times alone.
//!
//! A case is small, and makes its own sample ([`samples`]): a new one is a
//! [`Case::new`] in the file of its group, and a line in `counts.txt`.

use std::sync::Arc;

mod actions;
mod brushes;
mod cutting;
mod joining;
mod paint;
mod reading;
pub mod samples;
mod shape_steps;
mod stack_steps;
mod whole_body;

#[cfg(test)]
mod counts_tests;

/// The sizes a brush is measured at, its radius in voxels: 3, 12 and 25 mm at
/// the quarter of a millimetre the application begins with. The small one is
/// most strokes, and the large one is where what is done to every voxel shows.
pub const RADII: [f32; 3] = [12.0, 48.0, 100.0];

/// What a case does once, all it needs having been made ready.
pub type Work = Box<dyn FnMut() + Send>;

/// One operation on one sample.
pub struct Case {
    /// `group/what/sample/size`, as `cargo bench` takes it for a filter.
    pub name: String,
    ready: Box<dyn Fn() -> Work + Send + Sync>,
}

impl Case {
    /// A case that `ready` makes the start of, which is not measured, and
    /// `run` does, which is. What is dropped after it is not measured either.
    pub fn new<S: Send + 'static>(
        name: impl Into<String>,
        ready: impl Fn() -> S + Send + Sync + 'static,
        run: impl Fn(&mut S) + Send + Sync + 'static,
    ) -> Self {
        let run = Arc::new(run);
        Self {
            name: name.into(),
            ready: Box::new(move || {
                let (mut start, run) = (ready(), Arc::clone(&run));
                Box::new(move || run(&mut start))
            }),
        }
    }

    /// The work from its start again.
    pub fn ready(&self) -> Work {
        (self.ready)()
    }
}

/// Every case, group by group.
pub fn all() -> Vec<Case> {
    [
        shape_steps::cases(),
        stack_steps::cases(),
        reading::cases(),
        actions::cases(),
        paint::cases(),
        brushes::cases(),
        joining::cases(),
        cutting::cases(),
        whole_body::cases(),
    ]
    .into_iter()
    .flatten()
    .collect()
}
