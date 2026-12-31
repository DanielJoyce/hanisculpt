#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
#
# Clippy for Windows and for macOS, from any machine: the code under
# `cfg(target_os)` that Linux's own clippy never sees (issue 192), and the tests
# as they are there, which the jobs of a release branch build. Clippy checks
# types and lints and links nothing, so it wants neither platform's tools. The
# gate's `platforms` step and CI's are this. The first argument, if there is
# one, is what cargo is run by (`scripts/cargo-serial.sh`).
#
# Both are linted, whichever fails. Whether a warning fails it is the caller's to
# say, by RUSTFLAGS, as for any clippy.
set -uo pipefail
cargo=${1:-cargo}
failed=0
for target in x86_64-pc-windows-msvc aarch64-apple-darwin; do
    rustup target list --installed | grep -qx "$target" || rustup target add "$target" || failed=1
    "$cargo" clippy --workspace --all-targets --target "$target" || failed=1
done
exit "$failed"
