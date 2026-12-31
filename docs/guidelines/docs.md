---
title: documents and prose
paths:
  - docs/
  - README.md
  - CHANGELOG.md
  - changelog.d/
---
# Documents and prose

- **No em-dashes,** in prose, comments, documents or commit messages, and no en-dash either: a range is "15 to 20". `scripts/no-dashes.sh` refuses both, and the HTML entities that draw them, in the checkout, as the gate's first step and in CI; where one is data, write its escape. Two hyphens for one are refused in the strings of every crate (`app/source_tests.rs`, issue 547); in comments nothing tells them from a flag or a table's rule, so there it is this sentence.
- **A number is measured, and says with what, or is arithmetic, and says so.** "Measured" is not written for something worked out. A speed quotes a before and an after and the machine (`docs/PERFORMANCE.md`). A new section goes there beside the one nearest to it in subject, not at the end, where every open pull request would conflict with it.
- **Say what is not done.** Each row of the "Where it stands" table of `docs/STUDIO-PLAN.md` says it, and so does each pull request. The plan holds the state and the decisions, not the story of a finished stage: that is in the pull request and in the history.
- **The plan and the README are kept current in the same pull request as the code:** the "Where it stands" table of `docs/STUDIO-PLAN.md` first.
- **A decision is recorded in the maintainer's words, with the date.** A paraphrase of a rule drifts; a quotation does not.
- **A document that describes code names the file and the function,** so that the next change to that code can find the sentence. When the code changes, the sentence changes in the same pull request. A document whose subject has gone goes with it (issue 466 cleared what had drifted).
- **`docs/help/*.md` are the application's Help,** compiled in by `app/help.rs`. They are for the user: what the interface does not say on screen goes here, with a ticket, and a new page is added to the list in `app/help.rs`.
- **The changelog is what a user can see,** and an entry is a file of its own: `changelog.d/<ticket>.md`, a heading (`### Fixed: what it was`), a blank line and the text, nothing else. A second entry of one ticket is `<ticket>-<words>.md`. A change after which older files do not open is `### Older files: ...`, shown first. The `beta` shows the headings, so a heading says the change. `scripts/changelog.py release` puts the entries in `CHANGELOG.md`; by hand only that release's summary goes there. A change nobody at the screen could notice has no entry.
- **Each fact has one home.** The state of a stage: `docs/STUDIO-PLAN.md`. Speed: `docs/PERFORMANCE.md`. Dependencies and why each is kept: `docs/DEPENDENCIES.md`. How to launch and drive it: `docs/DRIVING-THE-APP.md`. How agents work: `docs/AGENT-WORKFLOW.md`. How a release is made: `docs/RELEASING.md`. What holds in one component: `docs/guidelines/`. Other documents link to it and do not repeat it.
- **The repository is public.** No path on anyone's machine, no name or address that is not already in the history, in a document, a ticket or a pull request.
- **A guide in `docs/guidelines/` is short enough to be shown whole** (under 4,500 characters), states what is so and what to use, and cites a ticket for what is not yet so. When a ticket it cites lands, the sentence is rewritten to say what is there.
