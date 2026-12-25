### Fixed: with the workbench out, some commands acted on the test piece

While the workbench was out, some commands took its test piece for the
sculpt:

- On the desktop, Install the update and restart restarted without asking,
  and the sculpt's unsaved work was lost.
- On the desktop, Recover autosave put the recovered work in place of the
  test piece, not the sculpt.
- In the browser, saving from the shelf saved the test piece under the
  sculpt's name and marked the sculpt's own work saved, and saving to the
  computer did the same.
- In the browser, opening a kept sculpt from the shelf did not ask about the
  sculpt's unsaved work.

Each of these now puts the sculpt back on the view first, as Save does.
