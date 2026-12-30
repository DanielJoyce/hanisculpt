// SPDX-License-Identifier: AGPL-3.0-only

//! Whether the tests that make virtual input devices may run (issue 194).
//!
//! `tablet::uinput_tests` and `spacemouse::uinput_tests` make a pen and a
//! puck through `/dev/uinput`. On a desktop where that is writable, which
//! membership of the `input` group or a seat's ACL makes it, they were made
//! on every `cargo test`: real devices, on the desktop the tests were run
//! from, that the session's compositor sees and the running application, if
//! there is one, adopts. So they run only when asked for, by setting
//! [`VARIABLE`] to `1`:
//!
//! ```sh
//! env HANI_TEST_UINPUT=1 scripts/cargo-serial.sh test --workspace a_virtual_
//! ```
//!
//! `hani-evdev`'s pen test asks the same variable, with a copy of these few
//! lines of its own: it cannot reach this crate. CI sets it, on a runner
//! that is thrown away after.

/// The variable that asks for them.
pub const VARIABLE: &str = "HANI_TEST_UINPUT";

/// Whether the test called `test` may make a virtual device. When it may
/// not, says so on the test binary's standard error, and how to ask.
///
/// Written to the stream itself rather than through `eprintln!`, which the
/// test harness keeps back unless the test fails: a skip that nobody sees is
/// a green tick from a test that never ran.
#[expect(clippy::disallowed_methods, reason = "past the harness, as said above")]
pub fn asked_for(test: &str) -> bool {
    if std::env::var_os(VARIABLE).is_some_and(|value| value == "1") {
        return true;
    }
    use std::io::Write as _;
    let _ = writeln!(
        std::io::stderr(),
        "skipping {test}: it makes a virtual input device on this machine. \
         To run it: env {VARIABLE}=1 scripts/cargo-serial.sh test --workspace a_virtual_"
    );
    false
}
