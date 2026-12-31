---
title: the application (hani-app)
paths:
  - crates/hani-app/
---
# The application: `hani-app`

- **The shape today.** One `Hani` of about 170 fields; one `Message` (`message.rs`), a feature's in an enum beside its handler (456); one `dispatch` in `app.rs`, guards before it, repairs after. Aim: sub-states (189).
- **Modules that share an idea live in one module named for it.** `app/` is a flat list (470).
- **A new feature is a module of its own under `app/`**, with a struct for its state and an enum for its messages: one field on `Hani`, one variant of `Message`.
- **A new message is classified.** What it does to the rest is its `Class`, given once in `Message::class()` (`app/message_class.rs`): one `match` with no wildcard. A new variant needs a kind there and a line in the walk of `app/message_class_tests.rs` to compile, as does one of an inner enum matched one by one. Copy no neighbour's kind. A guard `update` asks of every message is a method of `Class`; ask each of a new kind.
- **Which card is on top is one order,** `TopCard` (`app/top_card.rs`): drawing, Escape, the modal guard and a device's buttons ask it. Under them: `app/escaping.rs`.
- **One gesture, one undo entry.** A change is committed once, as the gesture ends, with all it changed (field, mask, paint). `Hani::commit(entry, in_hand, name)` files it: undo says the name and puts the hand back (`BodyInHand`). **A drag has one end,** `Hani::end_the_drag` (`app/dropped_drag.rs`), let go or taken away; no `self.drag = None`. **Strokes laid by later frames wait in one queue** (`app/rows.rs`, `Class::lets_rows_wait`). A gesture ends on the document it was made on: every swap goes through `Hani::replace_document` (`app/flush.rs`), which, like a close, calls `Hani::end_gestures` first (a new gesture gets a line there, a row, layer or point kept by name one in `let_go_of_what_it_named`). What a number owes is also paid by the next thing a person does (`Hani::pay_what_others_owe`, asked of `Class::done_by_a_person`: not an answer, a hover or a device moving; a puck button pays).
- **A message is one change of tool:** a tool passed through keeps its numbers (`app/tool_own.rs`).
- **What a tool takes is `Hani::takes`** (`app/takes.rs`).
- **The status line is said after an action (447):** `Status::refused` if what was asked was not done, else `told` (`app/status.rs`); nothing asks its words. `Hani::say` is for what is no message of its own. Words for the engine's reports, refusals: `app/reports.rs`, `app/refused_*.rs`.
- **No `self.update(Message::...)` from inside an update.** 25 do (461). Call the handler.
- **A save, a browser's too, ends with its answer** (`app/saving.rs`), not its press; what lets the document go waits for it (`Class::waits_for_a_save`) or goes on without it (`app/save_waits.rs`), a test `settle_saves`. A file chosen goes in by `replace_now` (`app/let_go.rs`).
- **What the document comes to is `Hani::charged`,** the bodies as Save counts them, and the pictures. A door that makes a body asks it: a row in `app/ceiling_doors_tests.rs`.
- **A restart into an update has one order,** at the head of `app/restart.rs`; no test starts a process. **The window closes by one door,** `Hani::leave`, after an export.
- **Long work goes beside the window by one door,** `begin_long_work` (`app/long_work.rs`): one at a time, on its own pool, meshed there; its loops ask `Progress` whether to end; a browser's at the next message; landed with no body in hand, card or bench up; an export always. No feature has its own thread; a model made ready has `beside_the_window`.
- **What is made once and kept is a `Cache`** (`app/cache.rs`), bounded: on `Hani`, or a static without one.
- **`outside.rs` starts programs and makes dialogs,** `links.rs` opens links; no test may.
- **The browser is the same code.** Differences have a seam (`web.rs`, `files.rs`, `paths.rs`, `app/clock.rs`, `app/in_browser.rs`), no new `cfg` in a feature. There `paths.rs` gives `None` and only saved sculpts are kept (`docs/WEB.md`).
- **The document is lent between updates** to the panic hook, for a lost card (`app/lost_card.rs`). Sharing its `Arc` panics.
- **One SHA-256,** `sha256.rs`.
- **One writer replaces a file:** `files::Replacement`, fronts `replace`, `write_replacing`. Links followed, not by the updater or the crash net; mode kept; read-only refused; old parts swept.
- **Tests drive it by its messages and pointer events** by `app/test_support.rs` (464).
- **Look at it on a screen** (`docs/DRIVING-THE-APP.md`): no test sees a handle or a widget picked.
