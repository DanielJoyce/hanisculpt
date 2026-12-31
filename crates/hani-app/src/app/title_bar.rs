// SPDX-License-Identifier: AGPL-3.0-only

//! The window has no frame of the system's, so its bar, its buttons and its
//! edges are drawn here and ask for what the system's would: a move, a resize,
//! a minimise, and a close, which asks about work first.

use super::*;

/// The bar, the buttons and the edges of the window, and its close.
#[derive(Debug, Clone)]
pub enum TitleBarMessage {
    /// The title bar was pressed: start moving the window. The bar IS the
    /// title bar -- the window is undecorated -- so this is what replaces the
    /// one the compositor would otherwise have drawn.
    Dragged,
    /// Double-click on the title bar, which everywhere means maximise.
    DoubleClicked,
    Minimise,
    Close,
    /// A press on one of the window's resize edges. Undecorated windows get no
    /// resize border from the compositor, so the application draws its own.
    ResizeStarted(iced::window::Direction),
    /// The window manager asked to close. Carries the window, because
    /// `exit_on_close_request(false)` means nothing closes it but us.
    CloseRequested(iced::window::Id),
}

impl Hani {
    /// What a message of the title bar does.
    pub(super) fn title_bar_changed(&mut self, message: TitleBarMessage) -> Task<Message> {
        match message {
            // The window is undecorated, so these four are the title bar the
            // compositor is no longer drawing. Each needs the window's id and
            // none of them has it, so each asks for it first.
            TitleBarMessage::Dragged => {
                return iced::window::latest().and_then(iced::window::drag);
            }
            // In a browser the host has the window: told, and the page left
            // alone. See `web::tell_host`.
            TitleBarMessage::DoubleClicked if cfg!(target_arch = "wasm32") => {
                crate::web::tell_host("maximise");
            }
            TitleBarMessage::Minimise if cfg!(target_arch = "wasm32") => {
                crate::web::tell_host("minimise");
            }
            TitleBarMessage::DoubleClicked => {
                return iced::window::latest().and_then(iced::window::toggle_maximize);
            }
            TitleBarMessage::Minimise => {
                return iced::window::latest().and_then(|id| iced::window::minimize(id, true));
            }
            // Routed through CloseRequested rather than closing directly, so
            // the unsaved-work prompt is the same one the compositor's close
            // button used to reach.
            TitleBarMessage::ResizeStarted(direction) => {
                return iced::window::latest()
                    .and_then(move |id| iced::window::drag_resize(id, direction));
            }
            TitleBarMessage::Close => {
                return iced::window::latest().and_then(|id| {
                    Task::done(Message::TitleBar(TitleBarMessage::CloseRequested(id)))
                });
            }
            // Not asked in a browser tab, where there is no quitting: see the
            // `Quit` arm of `run_pending`. A hosting webview is asked for.
            TitleBarMessage::CloseRequested(_)
                if cfg!(target_arch = "wasm32") && !crate::web::window_buttons() => {}
            TitleBarMessage::CloseRequested(id) => return self.guard(PendingAction::Quit(id)),
        }
        Task::none()
    }
}
