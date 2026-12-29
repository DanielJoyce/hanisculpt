---
title: the application (hani-app)
paths:
  - crates/hani-app/
---
# The application: `hani-app`

Interface, settings and devices have guides of their own.

- **The shape today.** One `Hani` struct of 162 fields, written from 88 files; one `Message` enum of 196 variants (`message.rs`); one `dispatch` in `app.rs` with guards before its match and repairs after it, in an order that matters. Aim: sub-states and sub-enums with their feature (issues 189, 456).
- **Modules that share an idea live in one module named for it,** as in `devices/`. `app/` is still a flat list of about 130 (issue 470).
- **A new feature is a module of its own under `app/`**, with a struct for its state and an enum for its messages: one field on `Hani`, one variant of `Message`.
- **A new message is classified.** What a message does to the rest (leaves the workbench, and so on) is answered once, in `Message::class()` (`app/message_class.rs`): one `match` with no wildcard, each arm spelling out every fact. A new variant does not compile until it has an arm there and a line in the walk of `app/message_class_tests.rs`, nor does one of an inner enum matched one by one. An inner enum matched whole is not asked (issue 491). Copy no neighbour's arm. A guard `update` asks of every message is a field of `Class`, not a new list.
- **The set of modal cards is written out three or four times,** in different orders, over about 17 fields; one `Modal` enum is issue 455. Until then a new card goes in every list; try Escape.
- **One gesture, one undo entry.** A change to the document is committed once, when the gesture ends, with everything it changed (field, mask, paint). Of 35 hand-built push sites `commit(entry, label)` is to be the one (issue 458): follow the nearest, no new shape. **A drag has one end,** `Hani::end_the_drag` (`app/dropped_drag.rs`), let go or taken from the hand; no `self.drag = None`. **Strokes laid by later frames wait in one queue** (`app/rows.rs`, `Class::lets_rows_wait`). A gesture ends on the document it was made on: every swap of the document goes through `Hani::replace_document` (`app/flush.rs`), which, like a close, calls `Hani::end_gestures` first; a new kind of gesture gets a line there; a new swap uses the door. What a number owes is also paid by the next thing a person does (`Hani::pay_what_others_owe`, asked of `Class::done_by_a_person`: not an answer, a hover or a device moving; a puck button pays).
- **A message is one change of tool** (`app/tool_own.rs`): the size, falloff and strength of a tool passed through inside it are neither put away nor first brought out. A handler that writes a tool's numbers and changes the tool in one message goes through `Hani::retool`.
- **What a tool takes is `Hani::takes`** (`app/takes.rs`; see the guide to panels).
- **The status line is said after an action, here.** `Hani::say` (`app/said.rs`) is for what is not a message of its own. The words are made here, not in the engine; one thing, one name (issue 447).
- **No `self.update(Message::...)` from inside an update.** 25 do, each running every guard again (issue 461). Call the handler.
- **A save, a browser's too, ends with its answer** (`app/saving.rs`), not its press; what lets the document go waits for it (`Class::waits_for_a_save`), a close can go ahead (`app/close_waits.rs`), a test `settle_saves`. A file chosen goes in by `replace_now` (`app/let_go.rs`).
- **A restart into an update has one order,** at the head of `app/restart.rs`; no test starts a process.
- **Long work goes beside the window by one door,** `begin_long_work` (`app/long_work.rs`): one at a time, on its own pool, meshed there; its loops ask `Progress` whether to end; landed with no body in hand, card or bench up. No feature has a thread of its own. A new global cache is bounded (issue 460).
- **The browser is the same code.** What differs is behind a seam (`web.rs`, `files.rs`, `paths.rs`, `app/clock.rs`, `app/in_browser.rs`), not behind a new `cfg` in a feature. In the browser every directory of `paths.rs` is `None` and only saved sculpts are kept (`docs/WEB.md`).
- **The document is lent between updates** to the panic hook, for a lost graphics card (`app/lost_card.rs`, issue 739). Nobody else shares its `Arc`: the next change would panic.
- **One SHA-256,** `sha256.rs` (`Hash`, `Hashing`, `of_file`), in both builds, for the updater's check and the library's names (issue 467).
- **One writer replaces a file:** `files::Replacement`, fronts `replace`, `write_replacing`. Links followed, not by the updater or the crash net; mode kept; read-only refused; old parts swept (issue 477).
- **Tests drive it by its messages and pointer events** through `app/test_support.rs`. No private copies (issue 464).
- **Then look at it on a screen** (`docs/DRIVING-THE-APP.md`): no test sees a handle or a widget picked.
