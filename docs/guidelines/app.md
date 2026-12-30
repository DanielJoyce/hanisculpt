---
title: the application (hani-app)
paths:
  - crates/hani-app/
---
# The application: `hani-app`

- **The shape today.** One `Hani` struct of 170 fields, written from 88 files; one `Message` enum of 196 variants (`message.rs`); one `dispatch` in `app.rs` guards before its match, repairs after it, in an order that matters. Aim: sub-states and sub-enums (issues 189, 456).
- **Modules that share an idea live in one module named for it,** as in `devices/`. `app/` is a flat list (issue 470).
- **A new feature is a module of its own under `app/`**, with a struct for its state and an enum for its messages: one field on `Hani`, one variant of `Message`.
- **A new message is classified.** What a message does to the rest (leaves the workbench, and so on) is answered once, in `Message::class()` (`app/message_class.rs`): one `match` with no wildcard, each arm spelling out every fact. A new variant does not compile until it has an arm there and a line in the walk of `app/message_class_tests.rs`, nor one of an inner enum matched one by one (one matched whole is not asked, issue 491). Copy no neighbour's arm. A guard `update` asks of every message is a field of `Class`, not a new list.
- **Which card is on top is one order,** `TopCard` (`app/top_card.rs`): drawing, Escape, the modal guard and a device's buttons ask it. Its fields: issue 455.
- **One gesture, one undo entry.** A change is committed once, as the gesture ends, with all it changed (field, mask, paint). `Hani::commit(entry, in_hand, name)` files it: undo says the name and puts the hand back (`BodyInHand`). **A drag has one end,** `Hani::end_the_drag` (`app/dropped_drag.rs`), let go or taken away; no `self.drag = None`. **Strokes laid by later frames wait in one queue** (`app/rows.rs`, `Class::lets_rows_wait`). A gesture ends on the document it was made on: every swap goes through `Hani::replace_document` (`app/flush.rs`), which, like a close, calls `Hani::end_gestures` first (a new gesture gets a line there, a row, layer or point kept by name one in `let_go_of_what_it_named`); a new swap uses the door. What a number owes is also paid by the next thing a person does (`Hani::pay_what_others_owe`, asked of `Class::done_by_a_person`: not an answer, a hover or a device moving; a puck button pays).
- **A message is one change of tool:** a tool passed through keeps its numbers (`app/tool_own.rs`).
- **What a tool takes is `Hani::takes`** (`app/takes.rs`; see the guide to panels).
- **The status line is said after an action, here.** `Hani::say` (`app/said.rs`) is for what is not a message of its own. The words are made here (issue 447).
- **No `self.update(Message::...)` from inside an update.** 25 do (issue 461). Call the handler.
- **A save, a browser's too, ends with its answer** (`app/saving.rs`), not its press; what lets the document go waits for it (`Class::waits_for_a_save`) or is told to go on without it (`app/save_waits.rs`), a test `settle_saves`. A file chosen goes in by `replace_now` (`app/let_go.rs`).
- **What the document comes to is `Hani::charged`,** as Save counts it, not `resident_bytes`. A door that makes a body asks it, with a row in `app/ceiling_doors_tests.rs`.
- **A restart into an update has one order,** at the head of `app/restart.rs`; no test starts a process. **The window closes by one door,** `Hani::leave`.
- **Long work goes beside the window by one door,** `begin_long_work` (`app/long_work.rs`): one at a time, on its own pool, meshed there; its loops ask `Progress` whether to end; landed with no body in hand, card or bench up. No feature has a thread of its own. A new global cache is bounded (issue 460).
- **The browser is the same code.** What differs is behind a seam (`web.rs`, `files.rs`, `paths.rs`, `app/clock.rs`, `app/in_browser.rs`), not behind a new `cfg` in a feature. In the browser every directory of `paths.rs` is `None` and only saved sculpts are kept (`docs/WEB.md`).
- **The document is lent between updates** to the panic hook, for a lost graphics card (`app/lost_card.rs`, issue 739). Nobody else shares its `Arc`: the next change would panic.
- **One SHA-256,** `sha256.rs`, in both builds (issue 467).
- **One writer replaces a file:** `files::Replacement`, fronts `replace`, `write_replacing`. Links followed, not by the updater or the crash net; mode kept; read-only refused; old parts swept (issue 477).
- **Tests drive it by its messages and pointer events** through `app/test_support.rs`. No private copies (issue 464).
- **Then look at it on a screen** (`docs/DRIVING-THE-APP.md`): no test sees a handle or a widget picked.
