---
name: pick
description: Help the maintainer choose which HaniSculpt tickets to work next - find them by number, by words of a title or by subject, read them against the code, report what each is and whether it is ready, suggest a queue, and on the maintainer's yes start the fix-queue skill on it. Use when the maintainer asks what to work on next, or asks for tickets to be looked over before they are fixed.
argument-hint: <issue numbers, words of a title, or a subject; nothing for everything open>
---

# Pick the tickets to work next

Asked for: $ARGUMENTS

You find the tickets, read them, say what each one is and suggest a queue. The maintainer chooses. Nothing is built, nothing is posted and nothing is closed here, and no fixer starts until the maintainer has said yes to a queue.

`CLAUDE.md` says not to stop for a question that a sensible default answers. This skill is the exception, and it is the whole of the exception: which tickets are worked is the maintainer's choice, and the skill exists to put it to them. Everything before the question is done without asking.

## 1. Find them

Read what was asked for as one or more of these:

- **Numbers** (`277`, `#277`, `290-298`): those tickets, whatever their state. `gh issue view <n> --json number,title,state,labels,updatedAt`. One that is closed, or that is a pull request, is said so in the report and not dropped silently.
- **Words of a title** (`decal`, `"insert brushes"`): `gh issue list --state open --search '<words> in:title' --limit 100 --json number,title,labels,updatedAt`.
- **A subject, or a kind of work** (`paint`, `what a user would trip on`, `cheap ones`, `tests and CI`): the same search without `in:title`, which looks in bodies and comments too, and then the whole list of what is open (`gh issue list --state open --limit 300 --json number,title,labels,updatedAt`), chosen from by title. Hardly any ticket here carries a label, so the kind of a ticket is read from its title and body, not asked of `--label`.
- **Nothing:** the whole list of what is open.

Three kinds of ticket are not work to pick, and are listed apart in the report:

- issue 299, the running list of what to look at on a screen;
- a ticket that tracks others or holds a survey (62, 199 and their like): what is picked is the tickets it names;
- a ticket that gathers reports (240): each report in it is its own piece of work, and its comments say which are mended. Suggest a report from it only with a ticket of its own, which the maintainer is asked to let you file.

If more than a dozen are found, make a short list by title before reading any in full, and say in the report how many were found, how many were read and what the rest were, in a line each or by group. Do not read a hundred tickets to choose five.

## 2. See what is in hand

`gh pr list` and `scripts/trees.sh --no-fetch --brief`. A ticket with an open pull request or a parked branch is not picked afresh: the report says where that work stands, and that it is finished or parked first (the `fix-queue` skill begins with the same check).

## 3. Read each one

No cargo and no launching the application: this is reading, and it may run beside a build.

Up to six tickets, read them yourself: `gh issue view <n> --comments`. More than six, hand the reading to `scout` agents, up to four at once, each with a share of the numbers, `model: "sonnet"` on the call, and this list as the form of its answer. A scout's lines come back to you; the tickets themselves do not fill your context, which the queue after this will read again on every turn. Then read in full only the ones you mean to suggest: their briefs will want it.

For each ticket, find:

1. **What it is:** a fault a user meets, a fault in the tests or CI, a cost (performance), a feature, a design to be settled, a question, a document.
2. **Whether it is still so.** Tickets here are often left open after the fault in their title was mended (277 stayed open after pull request 280), and many were "read from the code" as it was weeks ago. Look: `git log origin/main --oneline -i --grep 'issue <n>'`, `gh pr list --state all --search '<n> in:title,body'`, and the function or file the ticket names, as it is on `main` today. Say "still so", "mended in <commit or pull request>, wants closing", "partly: what is left is ..." or "could not tell by reading: it wants running".
3. **What the maintainer has said on it,** quoted. Comments written by sessions are posted under the maintainer's login too, so the author's name does not tell them apart: the maintainer's words are the ones a comment quotes as theirs, and the short ones in their own voice.
4. **Whether a fixer could start on it today.** Ready: there is a way to make it happen or a clear statement of what is wanted, and no decision is open. Not ready: it waits on a decision of the maintainer's (say the question, in one line, with the answer you would give), on a design, on being seen on a screen, on another ticket, or on macOS or Windows, which nothing here builds.
5. **How large,** as a guess and called one: small (one fixer, most likely one round of review), middling, or large (a stage of the plan: suggest the first piece of it that is a finished thing on its own, since a pull request into `main` is never a part of one).
6. **What it touches** (the module or the files), and so which tickets have one cause and belong in one pull request, which are the same ticket twice, and which stand on another.

Mark what you say as read from the ticket, read from the code, or guessed.

## 4. The report

To the maintainer, in the reply, not in a file and not on GitHub. Short enough to be read at one sitting:

1. **One line:** what was searched for, how many were found, how many read.
2. **A table of what was read,** one row a ticket: number, title cut short, what it is, still so or not, ready or what it waits on, size.
3. **The queue you suggest,** numbered in the order to take it, one line an entry: the ticket or the group that makes one pull request, and why it is there and in that place. Order it by these, the first that tells two entries apart:
   - a fault a user meets before a fault only a test shows, and either before a feature;
   - a ticket that others stand on before the ones that stand on it;
   - what is small and sure before what is large or may turn out to need a design.

   Keep it to what one lead session can land: five pull requests at most, fewer if any is large. `fix-queue` says what a queue costs and why one queue is one session. What is left over that is ready is named as the queue after this one.
4. **Not suggested, and why,** a line each: waits on a decision (the questions, numbered, so that the maintainer can answer them in the same reply), waits on a screen, too large as it stands, already in hand.
5. **Housekeeping you found on the way,** as proposals: tickets that look mended and want closing, tickets that are one ticket twice. Close nothing and comment on nothing unless the maintainer says so for that ticket.

## 5. Ask, once

Put the queue to the maintainer and end the turn. With AskUserQuestion where it is to be had: the queue as suggested, the first entry only, or none of it; a different list typed in is always open to them. The question must stand on its own, so it names the tickets and the order, not "the queue above".

- **Yes, or a different list:** the maintainer's list is the queue, in their order, though it differs from yours. If it holds a ticket you reported as not ready, say once what it waits on and take their word.
- **Answers to the numbered questions** are decisions: they go into the fixer's brief in the maintainer's words, with the date.
- **Housekeeping said yes to:** do it now, before the queue: `gh issue close <n> --comment` naming the commit or pull request that mended it, or the ticket it repeats.
- **No, or no answer:** stop there. The report is the whole of what was done.

## 6. Start the queue

Start the `fix-queue` skill with the numbers in the order agreed. It is the lead's loop and it takes over from here: you do not brief a fixer from this skill.

What was read here is not read again there. The tickets, the grouping and the order are settled, and what the maintainer said yes to is its "say the order to the maintainer". Its check of what an earlier queue left behind was step 2 here. It begins at the first brief.
