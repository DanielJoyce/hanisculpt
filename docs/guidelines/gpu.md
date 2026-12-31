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

- **No UI toolkit here.** The renderer takes a device, a queue and a target format and draws into the view it is handed; the Iced glue is the application's (`viewport.rs`). It prints nothing (532): `lib.rs` denies it outside test code (`testing.rs` has a reasoned `expect`), and `stderr()` by hand.
- **Not every build machine has a graphics card.** A change for the speed of a frame quotes `benches/render.rs` or `benches/uploads.rs` from one that has, and names it (`docs/PERFORMANCE.md`), or says it could not.
- **A mesh goes to the card through the pool's staging** (`staging.rs`, 723): kept, mapped parts, submitted by the pool in upload order; with none back a block goes by `write_buffer`: no wait. `draw` and `draw_body` first send the part not full; whatever else reads the pool's buffers calls `send_uploads` before it, and nothing else writes them. The browser keeps `write_buffer`.
- **A brick can be drawn with the mesh another body has there** (`MeshPool::hand_on`): one mesh, until both let go.
- **A device can go** (its driver reset or updated): `app/lost_card.rs`, 739. The window opens again on a new one; what is sent only once is sent again in `card_back`.
- **The offscreen tests are the end-to-end run** (`tests/offscreen.rs`): they render to a texture on lavapipe and check pixels. With no adapter one fails where `HANI_REQUIRE_ADAPTER=1` is set, which CI and the gate set for every test, and skips elsewhere, printing "skipping the ... test" (483). CI's step for it and the gate's `gpu` step also fail when no test of `tests/offscreen.rs` ran. A new one takes its device through `Harness::new("what it draws")` and never passes having drawn nothing.
- **A test asks `hani_gpu::testing` for its device** (`src/testing.rs`; the application's tests have it by the `test-support` feature): `device_or_skip("...")`, which with no adapter fails or skips as above; the bare `device()` is refused by `clippy.toml` (483). Another way to an adapter asks `testing::no_adapter`. A device holds a turn until dropped: two instances in one process ended in SIGSEGV (493, 247). iced's instance (`app/pressing.rs`), kept to its process's end, is in no turn: `cargo test` can still end so, nextest cannot (523). Nothing else in a test makes a `wgpu::Instance` (`clippy.toml`); code that makes one itself is tested under `testing::turn()`. A handle kept past its `TestDevice` fails the test (`Last`).
- **A formula that is in WGSL and in Rust is held equal by a test that runs both.** `flakes.rs` is the shader's hash in Rust. A frame is held to `lights.rs` by `assert_is_the_twin`. A test that compares the shader with a copy of itself frozen in the test cannot fail (371, 427): do not write one.
- **`renderer.rs` has 2 tests of its own for about 1,100 lines;** `overlay.rs` has 1. What is added has an offscreen test that fails without it.
- **What the application hands the renderer each frame is `SharedFrame`** (`viewport.rs`): 22 locks taken one at a time, so a frame could read halves of two updates (guessed; 461). A new value joins a group that is set together, not a twenty-third lock.
- **What the shader draws of a body's paint is decoded by the engine's arithmetic.** `sculpt.wgsl` repeats the engine's decode of the cavity byte and of a paint's sRGB: `the_shader_decodes_cavity_the_way_the_engine_encodes_it` and `the_shader_decodes_srgb_the_way_the_engine_does` (`renderer.rs`) run the shader's lines, transcribed, against the engine for every byte. `a_bodys_paint_is_drawn_over_what_is_under_it_by_its_coverage` (`tests/offscreen.rs`) holds a coat's coverage. A change to how paint, a finish or a blend is drawn comes with such a test.
- **Shaders are `src/shaders/*.wgsl`.** A constant shared with Rust is Rust's: `shaders.rs` puts it before the sculpt shader's source (463). A uniform block has a line in `BLOCKS` (`uniform_tests.rs`), or a test fails: its members are the struct's by name, offset, size and type (487).
- **The browser draws with the same renderer:** the gate's wasm clippy covers this crate.
- **A body that leaves goes by `Hani::let_go_of`** (`app/meshing.rs`); those that stay are not marked. The pool only counts what it refused while full: where room is made `offer_what_was_refused` marks all if any was.
- **Meshing is the cost of a stroke that the engine does not see:** what a stamp dirties is remeshed (`app/meshing.rs`, `mesh_pool.rs`). A change to what is marked dirty quotes `what_a_stroke_costs` before and after.
