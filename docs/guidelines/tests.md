---
title: tests
paths:
  - crates/*/tests/
  - crates/*/benches/
  - crates/hani-core/src/testing.rs
  - crates/hani-app/src/app/test_support.rs
  - "**/*_tests.rs"
  - "**/tests.rs"
  - "**/proptest-regressions/**"
---
# Tests

**No mutation testing** (2026-11-23). Instead: contracts (`debug_requires`, `debug_ensures`), property tests (`proptest`), integration tests that drive the application by its messages and pointer events, and unit tests on worked fixtures. Then a screen.

- **A test can fail.** One that compares a shader with a copy of itself frozen in the test, or a value with the constant it is set from, cannot (issues 371, 427). Take the mend out and watch it fail.
- **The shared helpers come first.** In the application, `app/test_support.rs`: `app`, `app_of_its_own` (folders no other test reads), `with_ball`, `update`, `press`, `release`, `same_field`, `field_kept`, `mask_bytes`, `body_bytes`, `painted`, `app_with_unsaved_work`, `imported_with`, `settle_long_work`, `Scratch`. In the engine, `hani_core::testing` (`docs/guidelines/core.md`). A float in a range is `float_in(low..high)`: proptest's own can trip its sampler (issue 534); `scripts/float_ranges.py` refuses those. Private copies remain (464): extend the shared one.
- **A whole body is read a brick at a time,** by `testing/readings.rs`, not by a loop of `sample_voxel` or `MaskField::at` (issue 195). Two bodies are compared (`same_bricks_and_field`), not digested; long bytes by `assert_same_bytes`, a file by `assert_file_holds`, which say where they part (616).
- **A test that draws takes its device from `hani_gpu::testing`,** in the renderer and in the application, and never makes a `wgpu::Instance` of its own (493; `docs/guidelines/gpu.md`). With no adapter it skips, or fails where `HANI_REQUIRE_ADAPTER=1` (CI, the gate): one rule, `testing::no_adapter` (483).
- **Know which door a helper uses.** `test_support::press` goes straight to the pointer handler and skips the guards of `update`. A test of what a user can do goes through `update`.
- **The cheapest test that states the rule.** A rule of the engine is tested there, not through the application. A fixture is as small as the rule allows (a whole coat: `with_ball(10.0)`); a costly one is built once, copies sharing the field. CI caps each suite's processor time and each test's, by the runner's speed (`scripts/test_cost.py`): lowered with faster tests, raised with a reason. One over 1 s says why.
- **A test waits for a thing, not for a time.** `Patience`, `waited_for`, `busy_until_waited_for` (763).
- **A moment in the past is `testing::ago`:** an `Instant` less a duration can panic.
- **One test a rule.** A matrix that grows as a product is covered by a covering array made and tested in the test, the full run an ignored instrument. Pick the strength by what it catches: the brush matrix of `brush/compound.rs` takes three at a time (145 cases of 1,728): pairs missed a planted fault.
- **A property test's regression seeds are committed** (`proptest-regressions/`). One that fails on CI has its `cc` line, its file's name and its minimal input whole in the log (184). A tolerance in a random-input test may be loose (the maintainer allows about two voxels) and is widened, not chased, when the rule itself holds.
- **A property test of a contract's rule is kept:** that fires only if called.
- **An exact status-line assertion is fine:** the words are part of what is promised.
- **Nothing writes outside its scratch folder.** `scripts/cargo-serial.sh` points the XDG directories and `TMPDIR` at scratch, and a test hands what it builds a `Places` of its own (issue 194). A test's temporary file is in a `Scratch`, gone however it ends (`.places()` is a `Places` in it); `app/scratch_tests.rs` refuses `temp_dir`, `"/tmp`, `"TMPDIR` elsewhere (issue 528). What many tests make alike is kept beside the binary (`app/kept_by_tests.rs`): the ball's meshes, the slabs in the brushes' pictures.
- **Doc examples in `hani-core`, `hani-gpu` and `hani-evdev` are not compiled or run** (`doctest = false` in their `Cargo.toml`, issues 427 and 483). A fenced block there is `text`; an example that must run is a unit test.
- **Ignored tests are instruments,** cited by a document or a ticket that says when to run them; fifteen are cited by nothing (issue 465, the maintainer's to decide).
- **A new test module starts in a file of its own** (`*_tests.rs`, issue 464).
- **A test is a process of its own** (cargo-nextest, `.config/nextest.toml`): what is kept in memory is made by each.
- **Run narrow, then the gate once.** `scripts/cargo-serial.sh check`, a test by name (`nextest run NAME`), `scripts/gate.sh --tests` with the modules touched; CI runs all.
