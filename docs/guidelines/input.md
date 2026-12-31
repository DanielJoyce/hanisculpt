---
title: pens, tablets and the SpaceMouse
paths:
  - crates/hani-evdev/
  - crates/hani-app/src/devices.rs
  - crates/hani-app/src/devices/
  - crates/hani-app/src/app/input.rs
  - crates/hani-app/src/app/pen.rs
  - crates/hani-app/src/app/pen_buttons.rs
  - crates/hani-app/src/app/spacemouse_panel.rs
  - crates/hani-app/src/app/pen_strokes.rs
  - crates/hani-app/src/app/touch.rs
---
# Pens, tablets and the SpaceMouse

- **Three platforms, one file a device.** The readers are the application's `devices/`. `devices/tablet.rs` and `devices/spacemouse.rs` each hold a Linux, a Windows and a macOS reader behind `cfg(target_os)`. A pull request's CI lints the other two from Linux (`scripts/clippy-platforms.sh`) and builds and runs them only on a push to `release/**` (the maintainer, 2026-11-30): a change to a Windows or macOS section says in the pull request that it was not run. Each `unsafe` block there says why it is sound, and arithmetic goes where Linux tests it (`devices/hid.rs`).
- **A change to what a reader gives the application is made in all three,** or the pull request says which were left and files a ticket.
- **`hani-evdev` is the little of evdev and uinput that is used, over `libc`.** It replaced the `evdev` crate on 2026-11-27 (`docs/DEPENDENCIES.md`). It is extended by what a reader needs and no further.
- **A device's tests make a virtual device** through `/dev/uinput` and write events to it. On a desktop those are real devices that the compositor and a running copy of the application see, so they run only when asked for, with `HANI_TEST_UINPUT=1` (`hani_evdev::uinput::asked_for`, issue 194), and say so when they skip. They wait for the node with `readable_node`, are named `a_virtual_...`, by which nextest runs them one at a time, and name the device `HaniSculpt test ...` or `hani-evdev test ...`, by which CI's udev rule opens its node (issue 321). CI asks for each by name and fails if one did not read its device.
- **A press goes down a chain of handlers and then a match on the tool** (`app/input.rs`); `self.tool` is compared at 35 places in 13 files (issue 461). A new tool joins the chain where its nearest relative is, and its press, move and release live in its own module. What the keys say a stroke is (`Begun`, `app/shift_smooths.rs`: does it smooth, which way does it go) is taken at the press and carried in the drag (issues 576, 601): ask `smoothing`, `stroke_direction` or `mask_op`, never the keys.
- **The window's edge is `PointerEvent::Left` and `Entered`** (issue 398). Moves with a button down are heard outside the window on X11, Windows, macOS and in the browser; under Wayland the surface hears `Left` only once the button is up, and never the release if it is lost. `Hani::a_release_unheard` (`app/dropped_drag.rs`) makes an `Entered` with nothing heard since `Left` the release it stands for, for every drag. Neither iced nor winit says whether a button is down as the pointer comes in.
- **Pressure, the curve and tilt are the pen's and not a brush's** (issue 445): `app/pen_settings.rs`, kept. What a pen setting drives is asked of every tool: the airbrush's drives its flow, and its size by *Size from pressure*.
- **The pen's settings and its and the tablet's buttons are `pen.conf`,** on the store (`devices/pen/buttons.rs`, `app/pen_buttons.rs`); the SpaceMouse's settings are `spacemouse.conf`, on it too (`spacemouse::Config`). Both follow the settings guide.
- **What a press of a button on the puck, the pen or the tablet does is asked of `Hani::device_buttons`** (`app/input.rs`): what it is set to, or its row lit with Preferences up, or nothing under any other card (`modal_open`). A press made under a card is never kept for when it closes: the puck's are taken before each message, and the pen's says so of itself (`PenPress::Under`).
- **S and U held are one gesture with two parts** (`app/sizing.rs`). A drag is anchored afresh wherever the number it moves is not what it last left it at, whoever changed it; nothing that changes a brush need tell it.
- **A sculpt stroke's samples are spaced by `stroke_spacing`** (`app/studio.rs`) and sized by `studio.sized`: an input path that makes stamps of its own skips both.
- **A ray through a pixel is `OrbitCamera::ray_through_pixel`.** Many rays at one body go by `RayBody` (`crates/hani-core/src/raycast.rs`), one by `Document::pick`: both begin at the body's box.
- **In a container, Xvfb and `xdotool` give the pointer, the wheel and, once the window has the focus, keys** (`docs/DRIVING-THE-APP.md`). What needs a pen is tried on the maintainer's machine, and the pull request says what was not tried.
