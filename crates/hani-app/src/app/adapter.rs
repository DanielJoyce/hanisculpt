// SPDX-License-Identifier: AGPL-3.0-only

//! The graphics adapter, named on the About card.
//!
//! Asked for by the maintainer among the features the About card missed:
//! name the graphics adapter it runs on. iced chooses the adapter inside
//! its compositor and hands the viewport only a device and a queue, which
//! cannot say which adapter they came from. The compositor itself can, and
//! iced asks it for `iced::system::information` (its `sysinfo` feature,
//! desktop only), so the line names the adapter the window is drawn with
//! and no second instance is made to ask again (issue 507).
//!
//! In the browser the build is WebGPU's alone, whose adapter wgpu never
//! names, so the line is that, made with no question asked.
//!
//! Asked once, when About is first opened, and kept.

use crate::message::Message;

/// The adapter the window is drawn with, named in a `GraphicsNamed`.
/// Answered by iced off the event loop's thread; with no compositor to ask
/// there is no answer, and the line stays as it is.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn asked() -> iced::Task<Message> {
    iced::system::information().map(|information| {
        Message::GraphicsNamed(named(
            &information.graphics_adapter,
            &information.graphics_backend,
        ))
    })
}

/// The browser's adapter, named in a `GraphicsNamed`: wgpu's WebGPU
/// backend gives no adapter a name (`AdapterInfo` there is always an empty
/// name and `BrowserWebGpu`), so nothing is asked.
#[cfg(target_arch = "wasm32")]
pub(super) fn asked() -> iced::Task<Message> {
    iced::Task::done(Message::GraphicsNamed(named(
        "",
        &format!("{:?}", wgpu::Backend::BrowserWebGpu),
    )))
}

/// An adapter as the card names it, from its name and its backend's.
fn named(name: &str, backend: &str) -> String {
    let name = name.trim();
    let name = if name.is_empty() { "unnamed adapter" } else { name };
    format!("{name} ({backend})")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An adapter is named by its own name and the backend it is driven
    /// through, and one with no name is still named.
    #[test]
    fn an_adapter_is_named_with_its_backend() {
        assert_eq!(named("  Radeon RX 7600 ", "Vulkan"), "Radeon RX 7600 (Vulkan)");
        assert_eq!(named("", "Vulkan"), "unnamed adapter (Vulkan)");
    }

    /// The backend is named as the compositor names it, which is wgpu's own
    /// name for it: the browser's line is the one it was when an instance
    /// was made to ask.
    #[test]
    fn the_backend_is_wgpus_name_for_it() {
        assert_eq!(
            named("", &format!("{:?}", wgpu::Backend::BrowserWebGpu)),
            "unnamed adapter (BrowserWebGpu)"
        );
    }
}
