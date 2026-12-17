---
title: the application (hani-app)
paths:
  - crates/hani-app/
---
# The application: `hani-app`

What holds for every file of the application. The interface, the settings and the input devices have guides of their own beside this one.

- **The shape today.** One `Hani` struct of 162 fields, written from 88 files; one `Message` enum of 196 variants (`message.rs`); one `dispatch` in `app.rs` with guards before its match and repairs after it, in an order its comments call load-bearing. The work is toward sub-states and sub-enums that live with their feature (issues 189, 456).
- **Modules that share an idea live in one module named for it,** as the device readers do in `devices/`. `app/` is still one flat list of about 130; grouping it by feature (the paint tools, the sculpt tools, the panels) is issue 470.
- **A new feature is a module of its own under `app/`**, with a struct for its state and an enum for its messages: one field on `Hani`, one variant of `Message`. Not six flat fields and six flat variants.
- **A new message is classified.** What a message does to the rest (keeps the gizmo armed, closes the welcome card, leaves the workbench, finishes the films, and so on) is answered once, in `Message::class()` (`app/message_class.rs`): one `match` with no wildcard, each arm spelling out every fact. A new variant of `Message` does not compile until it has an arm there and a line in the walk of `app/message_class_tests.rs`, and neither does a new variant of an inner enum that `class()` matches one by one (the pointer's events, a finger's phases, the shelf's messages). An inner enum matched whole, such as `WorkbenchMessage`, is not asked: each of its messages takes the answer of the whole, and issue 491 holds that. Ask each fact of it; do not copy a neighbour's arm. A guard that `update` asks of every message is a field of `Class`, not a new list.
- **The set of modal cards is written out three or four times,** in different orders, over about 17 fields; one `Modal` enum is issue 455. Until then a new card is added to every list, and Escape is tried through it on a screen.
- **One gesture, one undo entry.** A change to the document is committed once, when the gesture ends, with everything it changed (field, mask, paint). There are 35 hand-built push sites; `commit(entry, label)` is to be the one (issue 458): find the nearest existing commit and follow it, do not invent a new shape of entry. A gesture ends on the document it was made on: every swap of the document goes through `Hani::replace_document` (`app/flush.rs`), which, like a close, calls `Hani::end_gestures` first; a new kind of gesture gets a line there, and a new swap uses the door, not `self.doc =`. What a number owes is also paid by the next thing a person does (`Hani::pay_what_others_owe`, asked of `Class::done_by_a_person`: not an answer that comes back, a hover or a device moving; a puck button pays).
- **What the tool in hand takes is `Hani::takes`** (`app/takes.rs`); issues 442 and 443 make the surfaces read it.
- **The status line is said after an action, here.** `Hani::say` (`app/said.rs`) is for what is not a message of its own. The words are made in the application and not in the engine, and one thing has one name on every surface (issue 447).
- **No `self.update(Message::...)` from inside an update.** There are 25, each running every guard again (issue 461). Call the handler.
- **Work off the frame and what is cached:** four patterns of background job and nine unbounded global caches exist (issue 460). Use one that is there; a new cache has a bound.
- **The browser is the same code.** The gate runs clippy for `wasm32-unknown-unknown`. What differs sits behind a seam (`web.rs`, `files.rs`, `paths.rs`, `app/clock.rs`, `app/in_browser.rs`), not behind a new `cfg` in a feature: there are 142 such lines in 31 files already. In the browser every directory of `paths.rs` is `None`, so nothing is kept but saved sculpts (`docs/WEB.md`).
- **One SHA-256,** `sha256.rs` (`Hash`, `Hashing`, `of_file`), the same in both builds: the updater's payload check and the library's names both use it (issue 467). A new need for a digest uses it too.
- **Tests drive it by its messages and pointer events** through `app/test_support.rs` (`app`, `with_ball`, `update`, `press`, `release`, `same_field`, `scratch`). There are 68 private copies of `fn update` and 58 of `fn app` (issue 464): use the shared ones.
- **Then look at it on a screen** (`docs/DRIVING-THE-APP.md`): handle picking and widget picking need a compositor, and no test sees them.
