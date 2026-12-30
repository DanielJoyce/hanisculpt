// SPDX-License-Identifier: AGPL-3.0-only

//! What the application is missing in a browser, named in one place.
//!
//! The web build is the same application compiled for `wasm32`. Most of it
//! needs nothing: the field, the brushes, the meshing and the renderer are
//! the same code. What a browser does not have is a file system the
//! application can name paths in, so a file picked in a dialog has no path:
//! every dialog is `files.rs`, which reads a picked file by its bytes, and
//! a reader that asked a picked file for its path would not build for the
//! browser. See `docs/WEB.md`.

/// Send a panic's message to the browser's console. Natively nothing: the
/// default hook already prints it.
pub fn console_panics() {
    #[cfg(target_arch = "wasm32")]
    std::panic::set_hook(Box::new(|info| {
        web_sys::console::error_1(&wasm_bindgen::JsValue::from_str(&info.to_string()));
    }));
}

/// Hand bytes to the browser as a download of the file `name`. Natively
/// nothing: files are written where they belong. See `files.rs`.
#[cfg(target_arch = "wasm32")]
pub fn download(name: &str, bytes: &[u8]) {
    glue::hani_download(name, bytes);
}

/// Open a link in a new tab. See `links.rs`, which decides which links.
#[cfg(target_arch = "wasm32")]
pub fn open_tab(link: &str) -> Result<(), String> {
    glue::hani_open_tab(link);
    Ok(())
}

/// A sculpt kept in the browser's own storage, as the list of them shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Stored {
    pub name: String,
    /// When it was saved, in the browser's own words for the user's locale.
    pub when: String,
    pub bytes: u64,
}

/// The sculpts kept in the browser, newest first.
pub async fn stored() -> Result<Vec<Stored>, String> {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        let listed =
            wasm_bindgen_futures::JsFuture::from(glue::hani_store_list()).await.map_err(said)?;
        let listed: js_sys::Array = listed.dyn_into().map_err(said)?;
        let field = |row: &wasm_bindgen::JsValue, key: &str| {
            js_sys::Reflect::get(row, &wasm_bindgen::JsValue::from_str(key)).unwrap_or_default()
        };
        Ok(listed
            .iter()
            .map(|row| Stored {
                name: field(&row, "name").as_string().unwrap_or_default(),
                when: field(&row, "when").as_string().unwrap_or_default(),
                bytes: field(&row, "size").as_f64().unwrap_or(0.0) as u64,
            })
            .collect())
    }
    #[cfg(not(target_arch = "wasm32"))]
    Err(NOT_HERE.to_string())
}

/// What tells a sculpt kept under a name from the next one kept under it:
/// when it was kept, and later than what it replaced, if it replaced any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp(pub u64);

/// A kept sculpt as it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub bytes: std::sync::Arc<Vec<u8>>,
    pub stamp: Stamp,
}

/// What a sculpt may be kept in place of, if its name is not free.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Over {
    Nothing,
    /// That one, and no other that has the name since.
    Only(Stamp),
    Anything,
}

/// Why a browser did not keep a sculpt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotStored {
    /// One it was not to be written over is kept under that name.
    Taken,
    /// It would not, in its own words.
    Refused(String),
}

/// Keep a sculpt's bytes in the browser under `name`, if that is free or has
/// what `over` allows. It is looked at in the write itself, so that nothing
/// can take the name between.
pub async fn store(name: String, bytes: Vec<u8>, over: Over) -> Result<Stamp, NotStored> {
    #[cfg(target_arch = "wasm32")]
    {
        let own = if let Over::Only(Stamp(stamp)) = over { Some(stamp as f64) } else { None };
        let put = glue::hani_store_put(&name, &bytes, over == Over::Anything, own);
        let answer = wasm_bindgen_futures::JsFuture::from(put)
            .await
            .map_err(|error| NotStored::Refused(said(error)))?;
        answer.as_f64().map(|stamp| Stamp(stamp as u64)).ok_or(NotStored::Taken)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        drop((name, bytes, over));
        Err(NotStored::Refused(NOT_HERE.to_string()))
    }
}

/// A sculpt from the browser, or `None` if none has that name.
pub async fn fetch(name: String) -> Result<Option<Found>, String> {
    #[cfg(target_arch = "wasm32")]
    {
        let found = wasm_bindgen_futures::JsFuture::from(glue::hani_store_get(&name))
            .await
            .map_err(said)?;
        if found.is_null() || found.is_undefined() {
            return Ok(None);
        }
        let field = |key: &str| {
            js_sys::Reflect::get(&found, &wasm_bindgen::JsValue::from_str(key)).unwrap_or_default()
        };
        Ok(Some(Found {
            bytes: std::sync::Arc::new(js_sys::Uint8Array::new(&field("bytes")).to_vec()),
            stamp: Stamp(field("saved").as_f64().unwrap_or(0.0) as u64),
        }))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        drop(name);
        Err(NOT_HERE.to_string())
    }
}

/// Take a sculpt out of the browser's storage.
pub async fn forget(name: String) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    {
        wasm_bindgen_futures::JsFuture::from(glue::hani_store_delete(&name))
            .await
            .map(drop)
            .map_err(said)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        drop(name);
        Err(NOT_HERE.to_string())
    }
}

/// Ask the browser to warn before the page is left, or stop asking. On
/// while there is work not saved. Natively nothing: the application asks
/// itself.
pub fn warn_on_leaving(warn: bool) {
    #[cfg(target_arch = "wasm32")]
    glue::hani_warn_on_leaving(warn);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = warn;
}

/// One `()` each time the page goes out of sight: another tab is shown, the
/// browser is put down, or the page is being left. Natively none.
pub fn hidings() -> iced::Subscription<()> {
    #[cfg(target_arch = "wasm32")]
    {
        iced::Subscription::run(|| {
            let (mut sender, receiver) = iced::futures::channel::mpsc::channel(1);
            // Full is one unread already, and gone is a page that is.
            let told = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
                let _ = sender.try_send(());
            });
            glue::hani_on_hidden(&told);
            // Listened to for as long as the page is there.
            told.forget();
            receiver
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    iced::Subscription::none()
}

/// Whether the window's own buttons (minimise, maximise, close) are drawn.
///
/// On the desktop, always. In a browser tab, never: the tab is the window,
/// and closing the drawing surface from inside it left a page that drew
/// nothing. A page hosted in a webview, which has no tab, asks for them:
/// `?window-buttons=1` in its address, or `window.hanisculpt =
/// { windowButtons: true }` set before the module loads. Pressed there,
/// they tell the host ([`tell_host`]) and leave the page alone. Asked once.
/// See `docs/WEB.md`.
pub fn window_buttons() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        static ASKED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ASKED.get_or_init(glue::hani_window_buttons)
    }
    #[cfg(not(target_arch = "wasm32"))]
    true
}

/// Tell the page's host a window button was pressed: `close` (once any
/// unsaved work has been saved or let go), `minimise` or `maximise`. Every
/// way a webview listens is tried; see the glue below and `docs/WEB.md`.
/// Natively nothing: the application has its own window.
pub fn tell_host(action: &str) {
    #[cfg(target_arch = "wasm32")]
    glue::hani_tell_host(action);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = action;
}

/// How many bytes of memory there are to hold a document, read once:
/// natively, the machine's (`sysinfo`); in a browser, the four gibibytes a
/// 32-bit address space holds, all of it, of which a document can have
/// only a part. `None` where the platform does not say. What the memory
/// ceiling's range runs up to (`app/ceiling.rs`).
pub fn memory() -> Option<u64> {
    #[cfg(target_arch = "wasm32")]
    {
        Some(4 << 30)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        static HAS: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
        let has = *HAS.get_or_init(|| machine_memory().total_memory());
        (has > 0).then_some(has)
    }
}

/// How many bytes of memory could be had now without taking any from another
/// program, asked afresh each time: natively what the machine says is
/// available (`sysinfo`), so what this application holds is out of it
/// already; in a browser the address space less what the page's memory has
/// grown to. That memory never shrinks, and what was freed in it can be used
/// again, so there the answer is the least there is. `None` where the
/// platform does not say. What a project is held to as it is opened
/// (`app/read_room.rs`).
pub fn spare_memory() -> Option<u64> {
    #[cfg(target_arch = "wasm32")]
    {
        const PAGE: u64 = 64 << 10;
        Some((4u64 << 30).saturating_sub(core::arch::wasm32::memory_size::<0>() as u64 * PAGE))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let spare = machine_memory().available_memory();
        (spare > 0).then_some(spare)
    }
}

/// The machine's memory as it stands now.
#[cfg(not(target_arch = "wasm32"))]
fn machine_memory() -> sysinfo::System {
    use sysinfo::{MemoryRefreshKind, RefreshKind, System};
    System::new_with_specifics(
        RefreshKind::nothing().with_memory(MemoryRefreshKind::nothing().with_ram()),
    )
}

/// A name for a sculpt saved before it was given one: the date and time.
pub fn fresh_name() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        let now = js_sys::Date::new_0();
        format!(
            "Sculpt {}-{:02}-{:02} {:02}.{:02}",
            now.get_full_year(),
            now.get_month() + 1,
            now.get_date(),
            now.get_hours(),
            now.get_minutes()
        )
    }
    #[cfg(not(target_arch = "wasm32"))]
    "Sculpt".to_string()
}

#[cfg(not(target_arch = "wasm32"))]
const NOT_HERE: &str = "there is no browser storage here";

/// What a refused promise said, as text.
#[cfg(target_arch = "wasm32")]
pub(crate) fn said(error: wasm_bindgen::JsValue) -> String {
    js_sys::Reflect::get(&error, &wasm_bindgen::JsValue::from_str("message"))
        .ok()
        .and_then(|message| message.as_string())
        .or_else(|| error.as_string())
        .unwrap_or_else(|| "the browser refused".to_string())
}

/// The browser's side: a download, and IndexedDB, which keeps bytes of any
/// size where `localStorage` keeps a few megabytes of text. Two object
/// stores, so that listing the sculpts reads their names and not their
/// bytes. Compiled into the module, so the page needs nothing of its own.
#[cfg(target_arch = "wasm32")]
mod glue {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = r#"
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
"#)]
    extern "C" {
        pub fn hani_on_hidden(told: &wasm_bindgen::closure::Closure<dyn FnMut()>);
        pub fn hani_store_put(
            name: &str,
            bytes: &[u8],
            anything: bool,
            own: Option<f64>,
        ) -> js_sys::Promise;
        pub fn hani_store_get(name: &str) -> js_sys::Promise;
        pub fn hani_store_delete(name: &str) -> js_sys::Promise;
        pub fn hani_store_list() -> js_sys::Promise;
        pub fn hani_download(name: &str, bytes: &[u8]);
        pub fn hani_warn_on_leaving(warn: bool);
        pub fn hani_open_tab(link: &str);
        pub fn hani_window_buttons() -> bool;
        pub fn hani_tell_host(action: &str);
    }
}
