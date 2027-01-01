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

/// What one of the two object stores answers, asked of the browser itself.
function asked_of(which, mode, ask) {
  return new Promise((done, failed) => {
    const opened = indexedDB.open("hanisculpt");
    opened.onerror = () => failed(opened.error);
    opened.onsuccess = () => {
      const t = opened.result.transaction(which, mode);
      const asked = ask(t.objectStore(which));
      t.oncomplete = () => { opened.result.close(); done(asked.result); };
      t.onabort = () => { opened.result.close(); failed(t.error); };
    };
  });
}

/// The name of what `work` throws, or null.
function refusal(work) {
  try { work(); return null; } catch (error) { return error.name; }
}

/// `work` with a method of one of the browser's own classes as `made` makes it.
async function with_its(which, method, made, work) {
  const real = which.prototype[method];
  which.prototype[method] = made(real);
  try { return await work(); } finally { which.prototype[method] = real; }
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

  async "a save that answers is one the browser has done"() {
    // Not one it was only asked for: the sculpt is unsaved until then.
    let complete = false;
    await with_its(IDBDatabase, "transaction", (real) => function (...them) {
      const t = real.apply(this, them);
      t.addEventListener("complete", () => { complete = true; });
      return t;
    }, async () => {
      await put("sculpt", bytes(1));
      holds(complete, "it answered before the browser was done");
    });
  },

  async "a save the browser stops is refused, and what was there stays"() {
    const stamp = await put("sculpt", bytes(1));
    const answer = await with_its(IDBObjectStore, "put", (real) => function (...them) {
      const asked = real.apply(this, them);
      if (this.name === "bytes") { this.transaction.abort(); }
      return asked;
    }, () => put("sculpt", bytes(1, 2), stamp).catch(() => "refused"));
    same(answer, "refused", "the answer");
    same(await kept("sculpt"), { bytes: [1], saved: stamp }, "kept");
    same((await store.hani_store_list()).map((row) => row.size), [1], "its size in the list");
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

  async "a stamp later than what is there is refused too"() {
    // Deleted in another tab, and another kept as it, by a clock set back.
    const own = await at(5000, () => put("sculpt", bytes(1)));
    await store.hani_store_delete("sculpt");
    await at(1000, () => put("sculpt", bytes(2)));
    same(await put("sculpt", bytes(3), own), "taken", "the answer");
  },

  async "a sculpt deleted meanwhile is kept again under its name"() {
    const own = await put("sculpt", bytes(1));
    await store.hani_store_delete("sculpt");
    holds((await put("sculpt", bytes(2), own)) !== "taken", "a free name was refused");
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

  async "a save over another has the time it was made"() {
    const first = await at(1000, () => put("sculpt", bytes(1)));
    same(await at(9000, () => put("sculpt", bytes(2), first)), 9000, "the stamp");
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
    same(await asked_of("bytes", "readonly", (those) => those.getAllKeys()), ["other"], "the bytes");
  },

  async "the list has the latest first, with its size"() {
    await at(1000, () => put("old", bytes(1)));
    await at(3000, () => put("new", bytes(1, 2, 3)));
    await at(2000, () => put("between", bytes(1, 2)));
    const rows = (await store.hani_store_list()).map((row) => [row.name, row.size]);
    same(rows, [["new", 3], ["between", 2], ["old", 1]], "the list");
    holds((await store.hani_store_list()).every((row) => row.when), "a row has no date");
  },

  async "a sculpt of which only a part is there is none"() {
    await put("no bytes", bytes(1));
    await put("no entry", bytes(1));
    await asked_of("bytes", "readwrite", (those) => those.delete("no bytes"));
    await asked_of("about", "readwrite", (those) => those.delete("no entry"));
    same([await kept("no bytes"), await kept("no entry")], [null, null], "kept");
  },

  async "what is kept is as it was when the save was asked for"() {
    // The application's memory, which it goes on writing to.
    const memory = bytes(9, 1, 2, 9);
    const saving = put("sculpt", memory.subarray(1, 3));
    memory.fill(7);
    await saving;
    same((await kept("sculpt")).bytes, [1, 2], "kept");
  },

  async "a settings text is kept, replaced whole and taken away"() {
    same(store.hani_kept_get("settings.conf"), undefined, "before anything is kept");
    store.hani_kept_put("settings.conf", "a = 1\n");
    store.hani_kept_put("settings.conf", "caf\u00e9 \u{1f3fa}\n");
    same(store.hani_kept_get("settings.conf"), "caf\u00e9 \u{1f3fa}\n", "kept");
    store.hani_kept_remove("settings.conf");
    same(localStorage.length, 0, "what is left");
  },

  async "a settings text is under a name of the application's own"() {
    // Every page of the site has the one storage.
    localStorage.setItem("settings.conf", "another page's");
    same(store.hani_kept_get("settings.conf"), undefined, "read");
    store.hani_kept_put("settings.conf", "ours");
    same(localStorage.getItem("settings.conf"), "another page's", "the other's");
    same(localStorage.getItem("hanisculpt/settings.conf"), "ours", "ours");
  },

  async "the names of what is kept are the application's own alone"() {
    same(store.hani_kept_names(), [], "before anything is kept");
    localStorage.setItem("another page's", "");
    store.hani_kept_put("keys.conf", "");
    store.hani_kept_put("brushes/caf\u00e9.brush", "");
    same(store.hani_kept_names().sort(), ["brushes/caf\u00e9.brush", "keys.conf"], "the names");
    const own = Object.getOwnPropertyDescriptor(window, "localStorage");
    Object.defineProperty(window, "localStorage", { ...own, get: () => null });
    try {
      same(refusal(() => store.hani_kept_names()), "SecurityError", "shut off");
    } finally { Object.defineProperty(window, "localStorage", own); }
  },

  async "another tab has the settings as they are"() {
    const tab = await another_tab();
    try {
      store.hani_kept_put("settings.conf", "one");
      same(tab.store.hani_kept_get("settings.conf"), "one", "there");
      tab.store.hani_kept_put("settings.conf", "two");
      same(store.hani_kept_get("settings.conf"), "two", "here");
    } finally { tab.close(); }
  },

  async "storage that is full says so by name, and what was there stays"() {
    store.hani_kept_put("settings.conf", "a = 1\n");
    const refused = refusal(() => store.hani_kept_put("settings.conf", "a".repeat(20 << 20)));
    same(refused, "QuotaExceededError", "the refusal");
    same(store.hani_kept_get("settings.conf"), "a = 1\n", "kept");
  },

  async "storage that is shut off says so by name, thrown or not there"() {
    // As Chrome does with a site's data blocked, and as some webviews do.
    const blocked = () => { throw new DOMException("Access is denied", "SecurityError"); };
    const own = Object.getOwnPropertyDescriptor(window, "localStorage");
    for (const get of [blocked, () => null]) {
      Object.defineProperty(window, "localStorage", { ...own, get });
      try {
        same(refusal(() => store.hani_kept_get("a")), "SecurityError", "a read");
        same(refusal(() => store.hani_kept_put("a", "")), "SecurityError", "a write");
      } finally { Object.defineProperty(window, "localStorage", own); }
    }
  },

  async "a settings text with half a character in it is not read"() {
    localStorage.setItem("hanisculpt/settings.conf", "a = \ud83c\n");
    same(refusal(() => store.hani_kept_get("settings.conf")), "Error", "the refusal");
  },
};

/// Each case has a browser that keeps nothing.
function emptied() {
  localStorage.clear();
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
    await tell({ begun: name });
    try { await emptied(); await run(); } catch (error) { wrong = String(error); }
    await tell({ name, wrong });
  }
  await tell({ done: Object.keys(CASES).length });
}
