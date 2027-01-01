// SPDX-License-Identifier: AGPL-3.0-only

//! The simple operations a brush is made of, and the brushes, timed by
//! Criterion (issue 934). The cases are `hani_core::testing::operations`.
//!
//! ```text
//! cargo bench -p hani-core --features test-support --bench operations
//! ```
//!
//! Criterion holds each to the run before and says what got slower, beyond
//! the noise. `-- --save-baseline NAME` keeps a run by name and `-- --baseline
//! NAME` holds this one to it; `-- action/smooth` runs the cases whose name
//! has that in it. `docs/PERFORMANCE.md` says what the groups are.

use std::time::Duration;

use criterion::{BatchSize, Criterion, SamplingMode, criterion_group, criterion_main};
use hani_core::testing::operations;

fn every_operation(criterion: &mut Criterion) {
    for case in operations::all() {
        let (group, rest) = case.name.split_once('/').expect("a group and a name");
        let mut group = criterion.benchmark_group(group);
        group.sampling_mode(SamplingMode::Flat);
        // One start alive at a time: a batch of them is a gigabyte.
        group.bench_function(rest, |bencher| {
            bencher.iter_batched_ref(|| case.ready(), |work| work(), BatchSize::PerIteration);
        });
        group.finish();
    }
}

/// Short, so that all of it is a thing to run often: ten samples of each, and
/// of those no more resamples than ten have to say.
fn quickly() -> Criterion {
    Criterion::default()
        .sample_size(10)
        .warm_up_time(Duration::from_millis(50))
        .measurement_time(Duration::from_millis(250))
        .nresamples(2_000)
        .noise_threshold(0.05)
        .configure_from_args()
}

criterion_group!(name = benches; config = quickly(); targets = every_operation);
criterion_main!(benches);
