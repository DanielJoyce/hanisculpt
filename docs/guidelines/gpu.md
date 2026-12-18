---
title: the renderer (hani-gpu)
paths:
  - crates/hani-gpu/
  - crates/hani-app/src/viewport.rs
  - crates/hani-app/src/app/meshing.rs
  - crates/hani-app/src/app/lighting.rs
  - crates/hani-app/src/app/overlay.rs
---
# The renderer: `hani-gpu`

- **No UI toolkit here.** The renderer takes a device, a queue and a target format and draws into the view it is handed; the Iced glue is the application's (`viewport.rs`). It prints nothing: `lib.rs` denies prints and `dbg!` outside tests, and the one print that stays, `testing.rs`'s skip, carries an `expect` with its reason (issue 532).
- **The build machine has no graphics card.** A change made for the speed of a frame says that it could not be measured here, or quotes `benches/render.rs` from a machine that has one, and names the machine (`docs/PERFORMANCE.md`).
- **The offscreen tests are the end-to-end run** (`tests/offscreen.rs`): they render to a texture on lavapipe and check pixels. With no adapter one fails where `HANI_REQUIRE_ADAPTER=1` is set, which CI and the gate set for every test, and skips elsewhere, printing "skipping the ... test" (issue 483). CI's step "Test the renderer, and confirm the offscreen render tests really ran" and the gate's `gpu` step also fail when no test of `tests/offscreen.rs` ran. A new offscreen test takes its device through `Harness::new("what it draws")` and never passes silently having drawn nothing.
- **A test asks `hani_gpu::testing` for its device** (`src/testing.rs`; the application's tests have it by the `test-support` feature): `device_or_skip("...")`, which with no adapter fails where `HANI_REQUIRE_ADAPTER=1` and skips with the words above elsewhere, or `device()`. A test that needs an adapter and comes by it another way (the application's `pressing::stands_down`) asks the same rule, `testing::no_adapter`, and does not write its own. A device comes with a turn that it keeps until it is dropped, so the tests that draw run one after another within a binary: two threads that each made an instance met a race in the Vulkan loader, and the application's test binary ended in SIGSEGV about one CI run in four (issue 493); two that each made one at the same moment met another in a driver's start, and the mesh pool's tests ended so 26 times of 100 (issue 247). The module has both stacks. Nothing else in a test makes a `wgpu::Instance`: `clippy.toml` refuses the type wherever it is written, `Instance::default()` too. A test of code that makes one itself holds `testing::turn()` round the call. A clone of a test's device must not outlive its `TestDevice`, which is where the turn ends; nothing checks that.
- **A formula that is in WGSL and in Rust is held equal by a test that runs both.** `flakes.rs` is the shader's hash in Rust. A test that compares the shader with a copy of itself frozen in the test cannot fail (issues 371, 427): do not write one.
- **`renderer.rs` has 3 tests of its own for about 1,100 lines;** `overlay.rs` has none. What is added there comes with an offscreen test that would fail without it.
- **What the application hands the renderer each frame is `SharedFrame`** (`viewport.rs`): 22 separate locks taken one at a time, so a frame could read half of one update and half of the next (guessed, not seen; issue 461). A new value joins a group that is set together, not a twenty-third lock.
- **What the shader draws of a body's paint is decoded by the engine's arithmetic.** `sculpt.wgsl` repeats the engine's decode of the cavity byte and of a paint's sRGB: `the_shader_decodes_cavity_the_way_the_engine_encodes_it` and `the_shader_decodes_srgb_the_way_the_engine_does` (`renderer.rs`) run the shader's lines, transcribed, against the engine for every byte. `a_bodys_paint_is_drawn_over_what_is_under_it_by_its_coverage` (`tests/offscreen.rs`) holds a coat drawn over the clay by its coverage. A change to how paint, a finish or a blend is drawn comes with such a test.
- **Shaders are `src/shaders/*.wgsl`.** A constant shared with Rust is declared once and passed in, or held by a test.
- **The browser draws with the same renderer:** the gate's wasm clippy covers this crate.
- **Meshing is the cost of a stroke that the engine does not see:** what a stamp dirties is remeshed (`app/meshing.rs`, `mesh_pool.rs`). A change to what is marked dirty quotes `what_a_stroke_costs` before and after.
