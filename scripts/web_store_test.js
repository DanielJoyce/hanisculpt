// SPDX-License-Identifier: AGPL-3.0-only
//
// The cases of `scripts/web_store_test.py`, which serves this file beside
// the application's own `web.js` and reads what `/report` is sent. The page
// at `/tab` is a second tab: it has the store too, in a world of its own.

import * as store from "/web.js";

globalThis.store = store;

const bytes = (...them) => new Uint8Array(them);
const put = (name, what, own, anything = false, of = store) =>
  of.hani_store_put(name, what, anything, own);
const REPLACE = true;

function same(got, wanted, what) {
  const [a, b] = [got, wanted].map((it) => JSON.stringify(it));
  if (a !== b) { throw new Error(`${what}: ${a}, and not ${b}`); }
}
function holds(it, what) { if (!it) { throw new Error(what); } }

/// What is kept as `name`: its bytes and its stamp, or null.
async function kept(name) {
  const found = await store.hani_store_get(name);
  return found && { bytes: Array.from(found.bytes), saved: found.saved };
}

/// The names in one of the two object stores, asked of the browser itself.
function names_in(which) {
  return new Promise((done, failed) => {
    const asked = indexedDB.open("hanisculpt");
    asked.onerror = () => failed(asked.error);
    asked.onsuccess = () => {
      const names = asked.result.transaction(which).objectStore(which).getAllKeys();
      names.onsuccess = () => { asked.result.close(); done(names.result); };
      names.onerror = () => { asked.result.close(); failed(names.error); };
    };
  });
}

/// `work` with the clock standing at `time`.
async function at(time, work) {
  const now = Date.now;
  Date.now = () => time;
  try { return await work(); } finally { Date.now = now; }
}

/// A second tab, once it has the store.
async function another_tab() {
  const tab = window.open("/tab");
  holds(tab, "the browser opened no second tab");
  while (!tab.store) { await new Promise((go) => setTimeout(go, 5)); }
  holds(tab.store !== store, "the second tab has the first one's store");
  return tab;
}

const CASES = {
  async "a free name is kept, and its stamp is the time"() {
    const before = Date.now();
    const stamp = await put("sculpt", bytes(1, 2, 3));
    holds(stamp >= before && stamp <= Date.now(), `the stamp is ${stamp}`);
    same(await kept("sculpt"), { bytes: [1, 2, 3], saved: stamp }, "kept");
  },

  async "a name that is taken is refused, and what has it stays"() {
    const stamp = await put("sculpt", bytes(1));
    same(await put("sculpt", bytes(2)), "taken", "the answer");
    same(await kept("sculpt"), { bytes: [1], saved: stamp }, "kept");
  },

  async "the stamp it has lets it be written over"() {
    const first = await put("sculpt", bytes(1));
    const second = await put("sculpt", bytes(2), first);
    holds(second > first, `${second} came after ${first}`);
    same(await kept("sculpt"), { bytes: [2], saved: second }, "kept");
  },

  async "a stale stamp is refused"() {
    const first = await put("sculpt", bytes(1));
    const second = await put("sculpt", bytes(2), first);
    same(await put("sculpt", bytes(3), first), "taken", "the answer");
    same(await kept("sculpt"), { bytes: [2], saved: second }, "kept");
  },

  async "Replace writes over whatever is there, and over nothing"() {
    const first = await put("sculpt", bytes(1));
    const second = await put("sculpt", bytes(2), undefined, REPLACE);
    holds(second > first, `${second} came after ${first}`);
    same(await kept("sculpt"), { bytes: [2], saved: second }, "kept");
    holds((await put("free", bytes(3), undefined, REPLACE)) > 0, "a free name was refused");
  },

  async "two saves in one millisecond have two stamps"() {
    await at(5000, async () => {
      const first = await put("sculpt", bytes(1));
      const second = await put("sculpt", bytes(2), first);
      same([first, second], [5000, 5001], "the stamps");
      same(await put("sculpt", bytes(3), first), "taken", "with the first one's");
    });
  },

  async "a clock set back gives no stamp a second time"() {
    const first = await at(5000, () => put("sculpt", bytes(1)));
    const second = await at(1000, () => put("sculpt", bytes(2), first));
    const third = await at(5000, () => put("sculpt", bytes(3), undefined, REPLACE));
    same([first, second, third], [5000, 5001, 5002], "the stamps");
  },

  async "of two tabs that save at once over one sculpt, one is refused"() {
    const tab = await another_tab();
    try {
      let own = await put("sculpt", bytes(0));
      for (let round = 1; round <= 20; round += 1) {
        // Each is the first to ask, by turns.
        const here = () => put("sculpt", bytes(round, 1), own);
        const there = () => put("sculpt", bytes(round, 2), own, false, tab.store);
        const turned = round % 2 === 0;
        const asked = turned ? [there(), here()] : [here(), there()];
        const answers = await Promise.all(asked);
        const refused = answers.filter((answer) => answer === "taken").length;
        same(refused, 1, `round ${round}: refused`);
        const first = answers[0] !== "taken";
        own = first ? answers[0] : answers[1];
        const who = first === turned ? 2 : 1;
        same(await kept("sculpt"), { bytes: [round, who], saved: own }, `round ${round}: kept`);
      }
    } finally { tab.close(); }
  },

  async "of two tabs that save at once under a free name, one is refused"() {
    const tab = await another_tab();
    try {
      for (let round = 0; round < 20; round += 1) {
        const name = `sculpt ${round}`;
        const asked = [put(name, bytes(1)), put(name, bytes(2), undefined, false, tab.store)];
        const answers = await Promise.all(asked);
        same(answers.filter((answer) => answer === "taken").length, 1, `${name}: refused`);
      }
    } finally { tab.close(); }
  },

  async "a save, a deletion and a save sent together are done in turn"() {
    const [first, , second] = await Promise.all([
      put("sculpt", bytes(1)),
      store.hani_store_delete("sculpt"),
      put("sculpt", bytes(2)),
    ]);
    holds(first !== "taken" && second !== "taken", `answered ${first} and ${second}`);
    same(await kept("sculpt"), { bytes: [2], saved: second }, "kept");
  },

  async "a deletion leaves nothing of it, and the rest alone"() {
    await put("sculpt", bytes(1));
    await put("other", bytes(2));
    await store.hani_store_delete("sculpt");
    same(await kept("sculpt"), null, "kept");
    same((await store.hani_store_list()).map((row) => row.name), ["other"], "the list");
    // Nor the bytes, which no list would show: they are most of it.
    same(await names_in("bytes"), ["other"], "the bytes");
  },

  async "the list has the latest first, with its size"() {
    await at(1000, () => put("old", bytes(1)));
    await at(3000, () => put("new", bytes(1, 2, 3)));
    await at(2000, () => put("between", bytes(1, 2)));
    const rows = (await store.hani_store_list()).map((row) => [row.name, row.size]);
    same(rows, [["new", 3], ["between", 2], ["old", 1]], "the list");
  },

  async "what is kept is as it was when the save was asked for"() {
    // The application's memory, which it goes on writing to.
    const memory = bytes(9, 1, 2, 9);
    const saving = put("sculpt", memory.subarray(1, 3));
    memory.fill(7);
    await saving;
    same((await kept("sculpt")).bytes, [1, 2], "kept");
  },
};

/// Each case has a browser that keeps nothing.
function emptied() {
  return new Promise((done, failed) => {
    const asked = indexedDB.deleteDatabase("hanisculpt");
    asked.onsuccess = done;
    asked.onerror = () => failed(asked.error);
    asked.onblocked = () => failed(new Error("the store was left open"));
  });
}

const tell = (what) => fetch("/report", { method: "POST", body: JSON.stringify(what) });

if (location.pathname === "/") {
  for (const [name, run] of Object.entries(CASES)) {
    let wrong = null;
    try { await emptied(); await run(); } catch (error) { wrong = String(error); }
    await tell({ name, wrong });
  }
  await tell({ done: Object.keys(CASES).length });
}
