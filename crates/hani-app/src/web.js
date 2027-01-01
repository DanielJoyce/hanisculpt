// SPDX-License-Identifier: AGPL-3.0-only
//
// The browser's side of `web.rs`, which says what each of these is for and
// has this file compiled into the module. The store is tested in a browser,
// this very file, by `scripts/web_store_test.py`.

const DB = "hanisculpt";
function opened() {
  return new Promise((done, failed) => {
    const asked = indexedDB.open(DB, 1);
    asked.onupgradeneeded = () => {
      asked.result.createObjectStore("about", { keyPath: "name" });
      asked.result.createObjectStore("bytes");
    };
    asked.onsuccess = () => done(asked.result);
    asked.onerror = () => failed(asked.error);
  });
}
function within(mode, work) {
  return opened().then((db) => new Promise((done, failed) => {
    const t = db.transaction(["about", "bytes"], mode);
    let answer;
    work(t, (value) => { answer = value; });
    t.oncomplete = () => { db.close(); done(answer); };
    t.onerror = () => { db.close(); failed(t.error); };
    t.onabort = () => { db.close(); failed(t.error || new Error("the browser stopped the save")); };
  }));
}
export function hani_store_put(name, bytes, anything, own) {
  const copy = bytes.slice();
  return within("readwrite", (t, answer) => {
    const asked = t.objectStore("about").get(name);
    asked.onsuccess = () => {
      const had = asked.result;
      if (had && !anything && had.saved !== own) { answer("taken"); return; }
      const saved = Math.max(Date.now(), had ? had.saved + 1 : 0);
      t.objectStore("about").put({ name, saved, size: copy.length });
      t.objectStore("bytes").put(copy, name);
      answer(saved);
    };
  });
}
export function hani_store_get(name) {
  return within("readonly", (t, answer) => {
    const about = t.objectStore("about").get(name);
    const asked = t.objectStore("bytes").get(name);
    asked.onsuccess = () => answer(about.result === undefined || asked.result === undefined
      ? null : { bytes: asked.result, saved: about.result.saved });
  });
}
export function hani_store_delete(name) {
  return within("readwrite", (t) => {
    t.objectStore("about").delete(name);
    t.objectStore("bytes").delete(name);
  });
}
export function hani_store_list() {
  return within("readonly", (t, answer) => {
    const asked = t.objectStore("about").getAll();
    asked.onsuccess = () => answer(asked.result
      .sort((a, b) => b.saved - a.saved)
      .map((row) => ({
        name: row.name,
        size: row.size,
        when: new Date(row.saved).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" }),
      })));
  });
}
const KEPT = "hanisculpt/";
// Asked for each time. Where a page may keep nothing, naming it throws a
// SecurityError, and some webviews have none.
function kept() {
  const storage = window.localStorage;
  if (!storage) { throw new DOMException("there is no storage", "SecurityError"); }
  return storage;
}
export function hani_kept_get(name) {
  const text = kept().getItem(KEPT + name);
  // Half a character would come across as another, and be written back so.
  if (text !== null && text.isWellFormed && !text.isWellFormed()) {
    throw new Error("it is not text");
  }
  return text === null ? undefined : text;
}
export function hani_kept_put(name, text) { kept().setItem(KEPT + name, text); }
export function hani_kept_remove(name) { kept().removeItem(KEPT + name); }
export function hani_kept_names() {
  return Object.keys(kept()).filter((name) => name.startsWith(KEPT)).map((name) => name.slice(KEPT.length));
}
export function hani_download(name, bytes) {
  const url = URL.createObjectURL(new Blob([bytes], { type: "application/octet-stream" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  document.body.appendChild(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 60000);
}
export function hani_open_tab(link) {
  window.open(link, "_blank", "noopener");
}
export function hani_window_buttons() {
  const asked = new URLSearchParams(window.location.search).get("window-buttons");
  if (asked !== null) { return asked === "" || asked === "1" || asked === "true"; }
  const host = globalThis.hanisculpt;
  return !!(host && host.windowButtons);
}
export function hani_tell_host(action) {
  const message = { source: "hanisculpt", action };
  const host = globalThis.hanisculpt;
  try { if (host && typeof host.onWindow === "function") { host.onWindow(action); } } catch (_) {}
  try { if (window.chrome && window.chrome.webview) { window.chrome.webview.postMessage(message); } } catch (_) {}
  try {
    const handlers = window.webkit && window.webkit.messageHandlers;
    if (handlers && handlers.hanisculpt) { handlers.hanisculpt.postMessage(message); }
  } catch (_) {}
  try { if (window.parent && window.parent !== window) { window.parent.postMessage(message, "*"); } } catch (_) {}
  window.dispatchEvent(new CustomEvent("hanisculpt-window", { detail: action }));
}
function leaving(event) { event.preventDefault(); event.returnValue = ""; }
export function hani_warn_on_leaving(warn) {
  window.removeEventListener("beforeunload", leaving);
  if (warn) { window.addEventListener("beforeunload", leaving); }
}
export function hani_on_hidden(told) {
  document.addEventListener("visibilitychange", () => { if (document.hidden) { told(); } });
}
