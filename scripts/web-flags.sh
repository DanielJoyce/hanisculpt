#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# The compiler's flags for the web version, for whoever builds or lints it:
# `scripts/web-build.sh`, the browser's clippy in CI and the gate's `wasm` step
# (issue 810). Not in `.cargo/config.toml`, whose flags cargo leaves out where
# RUSTFLAGS is set, as it is in all three.
#
# WebAssembly's vector instructions, which every browser had before it had
# WebGPU, without which there is no web version (docs/WEB.md): the rolling
# ball's floods take under half the time with them (issue 803).
echo "-C target-feature=+simd128"
