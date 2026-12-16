// SPDX-License-Identifier: AGPL-3.0-only

//! The pen, the tablet and the SpaceMouse, and what reads them.
//!
//! [`pen`] is the pen as the compositor gives it, a pointer for the whole
//! interface. [`tablet`] and [`spacemouse`] read the stylus and the puck from
//! the device itself, each with a reader for Linux, for Windows and for
//! macOS in the one file. What those readers stand on differs by platform:
//! `/dev/input` through `hani-evdev` on Linux (`input_watch`), HID on macOS
//! (`raw_hid`) and Raw Input on Windows (`raw_input`). Windows and macOS need
//! Pointer Input, Wintab or IOKit for more than that, which is separate work
//! and not a port of the Linux reader.
//!
//! What a press, a pressure or a button then does is the application's
//! (`app/input.rs`, `app/pen.rs`, `app/pen_buttons.rs`, `app/pen_strokes.rs`,
//! `app/touch.rs`).

// `/dev/input` is Linux only, and so is everything that reads it: the stylus
// in `tablet` and the puck in `spacemouse` both sit behind the same gate.
#[cfg(target_os = "linux")]
pub(crate) mod input_watch;
// The pen from the compositor, as a pointer for the whole interface.
pub(crate) mod pen;
// Reading HID devices on macOS and on Windows, the way `input_watch` reads
// them on Linux. Both the pen and the puck come through whichever applies.
#[cfg(target_os = "macos")]
pub(crate) mod raw_hid;
#[cfg(target_os = "windows")]
pub(crate) mod raw_input;
pub(crate) mod spacemouse;
pub(crate) mod tablet;
// Whether the tests that make virtual pens and pucks may run (issue 194).
#[cfg(all(test, target_os = "linux"))]
pub(crate) mod uinput_opt_in;
