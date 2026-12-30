---
title: the interface (panels and controls)
paths:
  - crates/hani-app/src/ui.rs
  - crates/hani-app/src/ui/
  - crates/hani-app/src/theme.rs
  - crates/hani-app/src/welcome.rs
  - crates/hani-app/src/app/panel.rs
  - crates/hani-app/src/app/tool_tab.rs
  - crates/hani-app/src/app/model_tab.rs
  - crates/hani-app/src/app/scene_tab.rs
  - crates/hani-app/src/app/preferences.rs
  - crates/hani-app/src/app/preferences/
  - crates/hani-app/src/app/kept_settings.rs
  - crates/hani-app/src/app/context.rs
  - crates/hani-app/src/app/cards.rs
  - crates/hani-app/src/app/rows.rs
  - crates/hani-app/src/app/rows/
  - crates/hani-app/src/app/rail.rs
  - crates/hani-app/src/app/shelf.rs
  - crates/hani-app/src/app/tips.rs
  - crates/hani-app/src/app/help.rs
  - crates/hani-app/src/app/in_browser.rs
  - crates/hani-app/src/app/workspace.rs
---
# The interface: panels and controls

- **The interface is controls, not prose.** The maintainer, 2026-11-24: "Keep ui clean." And 2026-11-28: an explanation of what a field is or does goes in a tooltip or in Help. On screen a control has its label, its value and its unit; a panel has a heading and a status line after an action. No caption that explains, no hint under a field, no path, no "this is kept in".
- **The widgets are in `crate::ui`:** `number` (with `.tip`, `.greyed`, `.greyed_because`, `.on_release`), `toggle` and `segmented_tips` (each with `_greyed` and `_unless`), `tip_greyed` and `tip_unless`, `heading`, `sub_label`, `disclosure`, `icon_button`, `picture_button`, `swatch_button`, `button_secondary`, `close_button` (the Close of a card or page over another), `tip`, `side_tip`. Colours and sizes are `theme.rs`'s. A panel is built from these; a new kind of control is added there, once, and not drawn by hand in a panel.
- **Every button says what it does on hover:** `every_button_says_what_it_does_on_hover` (`ui.rs`) holds it.
- **Grey out, or do not show** (issue 333). Greyed when the control can be live again in this workspace; not shown when it never applies there. Never shown live and read by nothing (issue 422, section 3.2). What each tool takes is one description (issues 441 to 444), `Hani::takes` in `app/takes.rs`: ask it whether a parameter is live, greyed or absent on the bar, the Space card and the dock, under which draft key, in what range and where it is kept. The S and U drags, the brackets and the mirror keys ask it and nothing else (`app/sizing.rs`, `Hani::toggle_mirror`; issue 442): each is heeded where the bar shows its number live, a cable's on Place too. The bar, the card and the dock draw by it (issue 443) and its tests hold them to it by key and tip; its table test `what_each_tool_takes_today` says, a line a tool, what it gives. Greyed for the tool in hand, a control says on hover the reason `Hani::why_greyed` gives; the sketch bar's other toggles not yet (issue 564). A control added for one tool is asked of every tool.
- **One quantity has one range, one step and one default,** wherever it is edited: the panel, the Space card, a drag in the viewport, a preset. Strength has steps of 0.01, 0.02 and 0.05 today (issue 444).
- **A typed number and a dragged one end the same way.** A number's `on_release` is sent when its slider is let go after it moved and when a value is entered, and what a slider not let go owes is paid by the next thing done that is not that number's, by a swap of the document and at a close (`ui::Release`, `app/flush.rs`, issues 425 and 496): the Up and Down keys and Ctrl and the wheel step a slider with no release. A save or an undo entry may hang on `on_release`; a slider pressed and let go without moving sends nothing.
- **A number's draft is its field's** (`ui/drafts.rs`, issue 459). A field is the surface it is drawn on (`Surface`: said once, by `Drafts::drawing` round the bar and round a card at the pointer), its name, and which thing of several it is a number of (`Field::of`: a light, a row, a layer of a body, a reference picture; by what it is and never by its place in a list). A draft is let go by *Enter*, by *Escape* in the field, by its own number changing on any road, by its field leaving the screen, and by another document or another thing under the same name being put in place (`Drafts::drop_all`, `Drafts::drop_all_of`). What changes a value does not clear drafts. `no_two_numbers_on_the_screen_share_a_draft` holds the fields apart. What *Enter* sends is worked out when it is pressed, and not when the field was drawn (`ui/entry.rs`), and a button beside a field sends a message that reads the draft then (`Message::WorkingSizeSet`).
- **Every setting kept in a file has a control,** in Preferences or beside its tool, in the same pull request as the setting.
- **What a browser cannot do is not shown there:** `in_browser::drawn` (`app/in_browser.rs`) is the one place that says so, and a test asks it both ways.
- **A feature's view lives with the feature.** `app/panel.rs` (3,870 lines) holds other features' views and is being broken up (issue 457): do not add to it.
- **What a user needs beyond a label** is a page of `docs/help/` (compiled in by `app/help.rs`), with a ticket.
- **Look at it on a screen** at more than one interface size and dock width before it merges.
