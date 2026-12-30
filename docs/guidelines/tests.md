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

Decided on 2026-11-23: **no mutation testing.** Instead: contracts (`debug_requires`, `debug_ensures`), property tests (`proptest`), integration tests that drive the application by its messages and pointer events, and unit tests on worked fixtures. Then it is looked at on a screen.

- **A test can fail.** One that compares a shader with a copy of itself frozen in the test, or a value with the constant it is set from, cannot (issues 371, 427). Take the mend out and watch it fail.
- **The shared helpers come first.** In the application, `app/test_support.rs`: `app`, `app_of_its_own` (folders no other test reads), `with_ball`, `update`, `press`, `release`, `same_field`, `field_kept`, `mask_bytes`, `body_bytes`, `painted`, `app_with_unsaved_work`, `imported_with`, `settle_long_work`, `Scratch`. In the engine, `hani_core::testing` (`docs/guidelines/core.md`). A float in a range is `float_in(low..high)`: proptest 1.12's own can trip its sampler (issue 534). There are 68 private copies of `fn update`, 58 of `fn app` and 78 ball fixtures (issue 464): extend the shared one.
- **A whole body is read a brick at a time,** by `testing/readings.rs`, never by a loop of `sample_voxel` or `MaskField::at` (issue 195). Two bodies are compared (`same_bricks_and_field`), not digested; long bytes by `assert_same_bytes`, a file by `assert_file_holds`, which print where they part (issue 616).
- **A test that draws takes its device from `hani_gpu::testing`,** in the renderer and in the application, and never makes a `wgpu::Instance` of its own (issue 493; `clippy.toml` refuses the type, and `docs/guidelines/gpu.md` says why). With no adapter it skips, and fails where `HANI_REQUIRE_ADAPTER=1` (CI, the gate): one rule, `testing::no_adapter`, asked and not copied (issue 483).
- **Know which door a helper uses.** `test_support::press` goes straight to the pointer handler and skips the guards of `update`. A test of what a user can do goes through `update`.
- **The cheapest test that states the rule.** A rule of the engine is tested in the engine, not through the application. A fixture is as small as the rule allows (a whole coat: `with_ball(10.0)`; `Relief::for_small_stamps`); a costly one is built once, its copies sharing the field. CI caps each suite's processor time, and each test's (`scripts/test_cost.py`): lowered as tests get faster, raised with a reason. A new test over a second says why.
- **A test waits for a thing, not for a time.** `Patience`, `waited_for`, `busy_until_waited_for` (issue 763).
- **A moment in the past is `testing::ago`,** no `Instant` less a duration: it can panic.
- **One test a rule.** A matrix that grows as a product is covered by a covering array generated in the test, with a test that it covers, the full run kept as an ignored instrument. Pick the strength by what it catches: the brush matrix of `brush/compound.rs` takes three at a time: pairs missed a planted fault.
- **A property test's regression seeds are committed** (`proptest-regressions/`). A tolerance in a random-input test may be loose (the maintainer allows about two voxels) and is widened, not chased, when the rule itself holds.
- **A property test of a contract's rule is kept:** a contract fires only when called.
- **An exact status-line assertion is fine:** the words are part of what is promised.
- **Nothing writes outside its scratch folder.** `scripts/cargo-serial.sh` points the XDG directories and `TMPDIR` at scratch, and a test hands what it builds a `Places` of its own (issue 194). A test's temporary file is in a `Scratch`, gone however it ends (`.places()` is a `Places` in it); `app/scratch_tests.rs` refuses `temp_dir`, `"/tmp`, `"TMPDIR` elsewhere (issue 528).
- **Doc examples in `hani-core`, `hani-gpu` and `hani-evdev` are not compiled or run** (`doctest = false` in their `Cargo.toml`, issues 427 and 483). A fenced block in a doc comment there is `text`; an example that has to run is a unit test.
- **Ignored tests are instruments** and are cited by a document or a ticket that says when to run them; fifteen are cited by nothing (issue 465, the maintainer's to decide).
- **Large test modules are moving out of the files they test** (issue 464): a new one of any size starts in a file of its own (`*_tests.rs`).
- **Run narrow, then the gate once.** `scripts/cargo-serial.sh check` first, a test by name meanwhile, `scripts/gate.sh --tests` with the modules touched at the end; CI runs all. One `update::apply` test fails as root (`CLAUDE.md`).
