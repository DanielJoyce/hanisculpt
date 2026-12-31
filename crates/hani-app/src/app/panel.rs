// SPDX-License-Identifier: AGPL-3.0-only

//! The window's frame: what stands where, the title bar, the resize grips and
//! what lies over the viewport. What each part draws is in the module of the
//! feature it is of (issue 457), and `view` calls it.
//!
//! Nothing here holds state of its own: each function reads `Hani` and returns
//! an `Element`.
//!
//! This is a child module of `app` rather than a sibling so that `Hani`'s
//! fields can stay private. A sibling would have forced every one of them to
//! `pub(crate)` just to draw them.

use std::sync::Arc;

use iced::widget::{
    button, column, container, mouse_area, opaque, rich_text, row, space, span, stack, text,
};
use iced::{Alignment, Element, Length, Padding};

use super::Hani;
use super::at_pointer::OpenMenu;
use crate::icon;
use crate::message::{Message, TopMenu};
use crate::theme;
use crate::ui::Surface;
use crate::viewport::Viewport;

impl Hani {
    pub fn view(&self) -> Element<'_, Message> {
        let timed = self.phases.enter(super::phases::Phase::View);
        self.drafts.begin_view();
        self.pictures.begin_view();
        let elsewhere = self.menu.is_some().then_some(Message::PressedElsewhere);
        let built = crate::ui::presses::whole(self.build_view(), &self.press_kept, elsewhere);
        // While the dock's handle is held, what follows the pointer over
        // the whole window. See `app/dock_width.rs`. A stack whether it is
        // held or not: the interface is the stack's first child either
        // way, so every widget keeps its state (what is scrolled, what is
        // typed in, the handle's own last press) when the layer comes and
        // goes. Wrapped only while held, the whole tree was another shape
        // and began again, and a double press on the handle was never one.
        let built = stack![built];
        let built: Element<'_, Message> = match self.dock_drag_layer() {
            Some(layer) => built.push(layer).into(),
            None => built.into(),
        };
        // Everything takes a pen as it takes a mouse. See `pen.rs`.
        let built = crate::pen::layer(
            built,
            self.interface_scale(),
            Message::PenSample,
            self.pen_routing(),
            Message::PenButton,
        );
        self.phases.leave(timed);
        built
    }

    /// The interface itself. [`Hani::view`] is this, timed.
    fn build_view(&self) -> Element<'_, Message> {
        let viewport = iced::widget::shader(Viewport::new(Arc::clone(&self.shared)))
            .width(Length::Fill)
            .height(Length::Fill);

        let well = container(viewport)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::viewport_well);

        // The view answers for the presses that reach it, and a finger's is
        // one only when it lifts, moves or has been held (`app/touch.rs`):
        // with the card shut as it went down, the tap that shut it sculpted.
        let well = crate::ui::presses::keeps(well, &self.press_kept);
        // The scale bar and the measure, under the overlay's own buttons
        // and whatever menu is up. See `app/measure.rs`.
        let scene = stack![well, self.rulers(), self.measure_controls(), self.overlay()];
        // The revolve's axis, while it is up. See `app/revolve.rs`.
        let scene = match self.revolve_layer() {
            Some(layer) => scene.push(layer),
            None => scene,
        };
        // The sketch of the cut or of Part's Line. See `app/sketching.rs`.
        let scene = match self.sketch_layer() {
            Some(layer) => scene.push(layer),
            None => scene,
        };
        // What says a piece off the workbench is not the model. See
        // `app/workbench.rs`.
        let scene = match self.workbench_banner() {
            Some(banner) => scene.push(banner),
            None => scene,
        };
        let scene = match self.menu {
            Some(OpenMenu::Tool(at)) => {
                scene.push(self.drafts.drawing(Surface::Pointer, || self.tool_menu(at)))
            }
            Some(OpenMenu::Cube(cube)) => scene.push(self.cube_menu_card(cube)),
            // The palette of brushes at the pointer. See `app/studio.rs`.
            Some(OpenMenu::Palette(_)) => {
                match self.drafts.drawing(Surface::Pointer, || self.palette_popup()) {
                    Some(palette) => scene.push(palette),
                    None => scene,
                }
            }
            // Over the whole window, below.
            Some(OpenMenu::Title(_)) | None => scene,
        };

        let body = column![
            self.header(),
            row![
                // The kinds of tool, and over the viewport the controls of
                // the one in hand. See `app/rail.rs` and `app/context.rs`.
                self.rail(),
                space().width(Length::Fixed(theme::S3)),
                column![
                    self.context_bar(),
                    container(scene).width(Length::Fill).height(Length::Fill)
                ]
                .spacing(theme::S2)
                .width(Length::Fill),
                // The room between the viewport and the dock, which is
                // dragged to set the dock's width. As wide as the room
                // beside the rail, which is why this row has no spacing of
                // its own. See `app/dock_width.rs`.
                self.dock_handle(),
                // The workspace's library and settings. See
                // `app/workspace.rs`.
                self.dock(),
            ],
            // What the last action did, once, at the foot. See `app/cards.rs`.
            self.status_bar(),
        ]
        .spacing(theme::S3)
        .padding(theme::S3);

        // The topmost card, over everything and an open menu too: it is modal,
        // and a menu drawn over it would be reachable while it is not. See
        // `app/top_card.rs`.
        if let Some((_, card)) = self.top_card_drawn() {
            return stack![body, card, self.resize_frame()].into();
        }

        match self.menu {
            // Over everything, and offset down past the bar it drops from.
            Some(OpenMenu::Title(which)) => stack![
                body,
                container(crate::ui::presses::keeps(self.top_menu_panel(which), &self.press_kept))
                    .padding(Padding { top: 40.0, ..Padding::ZERO }),
                self.resize_frame(),
            ]
            .into(),
            _ => stack![body, self.resize_frame()].into(),
        }
    }

    /// The window's resize frame: eight invisible strips around the edges.
    ///
    /// An undecorated window gets **no resize border from the compositor** --
    /// Wayland has no concept of one for a client that has taken over its own
    /// decoration -- so without this the window cannot be resized at all. That
    /// was the state for exactly as long as it took to notice.
    ///
    /// Laid over the whole application as a `stack!` layer. That works because
    /// iced 0.14's stack layers do NOT block what is underneath: only the
    /// strips carry a `mouse_area`, and the large `space` in the middle
    /// handles no events, so every press that is not on an edge falls straight
    /// through to the application.
    fn resize_frame(&self) -> Element<'_, Message> {
        use iced::window::Direction;

        // Thin enough not to steal presses from a maximised panel's edge,
        // thick enough to hit on a 1.5x display, where this is nine physical
        // pixels.
        const EDGE: f32 = 6.0;
        const CORNER: f32 = 14.0;

        let grip = |width: Length, height: Length, direction: Direction| {
            mouse_area(space().width(width).height(height))
                .on_press(Message::ResizeStarted(direction))
                .interaction(match direction {
                    Direction::North | Direction::South => {
                        iced::mouse::Interaction::ResizingVertically
                    }
                    Direction::East | Direction::West => {
                        iced::mouse::Interaction::ResizingHorizontally
                    }
                    Direction::NorthWest | Direction::SouthEast => {
                        iced::mouse::Interaction::ResizingDiagonallyDown
                    }
                    Direction::NorthEast | Direction::SouthWest => {
                        iced::mouse::Interaction::ResizingDiagonallyUp
                    }
                })
        };
        let corner = |direction| grip(Length::Fixed(CORNER), Length::Fixed(CORNER), direction);

        column![
            row![
                corner(Direction::NorthWest),
                grip(Length::Fill, Length::Fixed(EDGE), Direction::North),
                corner(Direction::NorthEast),
            ],
            row![
                grip(Length::Fixed(EDGE), Length::Fill, Direction::West),
                space().width(Length::Fill).height(Length::Fill),
                grip(Length::Fixed(EDGE), Length::Fill, Direction::East),
            ]
            .height(Length::Fill),
            // Aligned to the END, because the row is as tall as the corners
            // and the strip is thinner: left at the default it sits at the TOP
            // of that row and leaves the window's last eight pixels -- the
            // ones anyone actually aims at -- uncovered. That is precisely how
            // this shipped the first time, with every edge resizing except
            // the bottom.
            row![
                corner(Direction::SouthWest),
                grip(Length::Fill, Length::Fixed(EDGE), Direction::South),
                corner(Direction::SouthEast),
            ]
            .align_y(Alignment::End),
        ]
        .into()
    }

    fn header(&self) -> Element<'_, Message> {
        // The wordmark, as ONE text run rather than two widgets side by side.
        // Two `text`s in a row cannot sit flush: a row's spacing applies
        // between them, and setting it to zero leaves the glyphs kerned as two
        // separate runs anyway. `rich_text` colours spans inside a single run,
        // which is what makes it read as HaniSCULPT and not Hani SCULPT.
        let wordmark = row![
            crate::logo::mark(24.0),
            rich_text::<(), Message, _, _>([
                span("Hani").color(theme::TEXT),
                span("SCULPT").color(theme::ACCENT),
            ])
            .size(theme::TEXT_SIZE),
        ]
        .spacing(theme::S2)
        .align_y(Alignment::Center);

        let menus = TopMenu::ALL.into_iter().fold(
            row![].spacing(theme::S2).align_y(Alignment::Center),
            |assembled, menu| {
                let button = button(text(menu.label()).size(theme::TEXT_SIZE_SMALL))
                    .padding(theme::PAD_BUTTON)
                    .style(if self.menu == Some(OpenMenu::Title(menu)) {
                        theme::tool_button_active
                    } else {
                        theme::section_heading
                    })
                    .on_press(Message::TopMenuToggled(menu));
                // Pressed with a menu open, it shuts it or opens its own.
                assembled.push(crate::ui::presses::keeps(button, &self.press_kept))
            },
        );

        // What the sculpt is called, and whether it has unwritten changes. The
        // star matches the window title, which shares `document_name`.
        let title =
            format!("{}{}", self.document_name(), if self.marked_unsaved() { "*" } else { "" });

        // The window controls. The window is undecorated, so if these are not
        // here there is no way to minimise, maximise or close it at all.
        //
        // Icons rather than the en dash, white square and multiplication sign
        // these used to be: a Unicode character is resolved through per-platform
        // font fallback, so the same three controls draw differently on another
        // machine. `window_control` carries the hover state in its background
        // because an icon cannot take the button's text colour.
        let control = |name: icon::IconName,
                       tip: &'static str,
                       close: bool,
                       message: Message|
         -> Element<'static, Message> {
            let button_of = crate::ui::icon_button(name, tip)
                .drawing(crate::ui::Drawing::Chrome)
                .fitted(Padding { top: theme::S1, bottom: theme::S1, left: 7.0, right: 7.0 })
                .on_press(message);
            if close { button_of.window_close() } else { button_of.window() }.into()
        };

        // The window's own buttons: on the desktop, and in a browser only
        // for a page a webview hosts, which asks for them. In a tab, the tab
        // is the window: closing the drawing surface from inside it left a
        // page that drew nothing and looked hung (seen by the maintainer,
        // 2026-11-27). See `web::window_buttons`.
        let window_buttons = if !crate::web::window_buttons() {
            row![]
        } else {
            row![
                control(icon::IconName::Minimise, "Minimise", false, Message::WindowMinimise),
                control(
                    icon::IconName::Maximise,
                    "Maximise",
                    false,
                    Message::TitleBarDoubleClicked,
                ),
                control(icon::IconName::Close, "Close", true, Message::WindowClose),
            ]
            .spacing(theme::S4)
        };

        let bar = row![
            wordmark,
            menus,
            text(title).size(theme::CAPTION_SIZE).color(theme::TEXT_MUTE),
            // The slack either side of the workspace switcher, so it sits in
            // the middle and the controls right. The status line that was
            // here is the status bar's now: see `status_bar`.
            space().width(Length::Fill),
            self.workspace_switcher(),
            space().width(Length::Fill),
            // Help, before the window's own buttons. See `app/help.rs`.
            self.help_button(),
            window_buttons,
        ]
        .spacing(theme::S4)
        .align_y(Alignment::Center);

        container(
            // Dragging the bar moves the window, and a double click maximises
            // it, because this IS the title bar now. `mouse_area` honours event
            // capture, so a press that lands on one of the buttons above is
            // taken by the button and never starts a drag.
            mouse_area(bar)
                .on_press(Message::TitleBarDragged)
                .on_double_click(Message::TitleBarDoubleClicked),
        )
        .padding(Padding { top: theme::S2, bottom: theme::S2, left: theme::S4, right: theme::S3 })
        .width(Length::Fill)
        .style(theme::panel)
        .into()
    }

    /// The stats readout over the viewport, and the button that opens it.
    ///
    /// Collapsed to a single icon by default. Seven lines of monospace sat
    /// permanently across the top-left of the model, which is the corner a
    /// sculpt is as likely to occupy as any other, and none of it is wanted
    /// while actually sculpting.
    ///
    /// **The mesh-pool warning is deliberately outside the collapse and shows
    /// in both states.** It does not report a statistic, it reports that part
    /// of the model is not on the screen, and this project has already shipped
    /// that failure twice as something the user had to go looking for. It is
    /// also not a flicker: `overflowed` clears only when the pool actually gets
    /// space back -- a whole-model rebuild, or a body being deleted -- so once
    /// it is up it stays up until the condition is really gone.
    fn overlay(&self) -> Element<'_, Message> {
        let pool = self.shared.stats();

        // `tool_toggle` rather than a style and a colour picked side by side:
        // the icon is a canvas drawn at a fixed colour and cannot follow the
        // button's foreground the way text does. See `icon.rs`'s header.
        let toggle: Element<'_, Message> =
            crate::ui::icon_button(icon::IconName::Info, "Frame stats")
                .drawing(crate::ui::Drawing::Chrome)
                .fitted(theme::S2)
                .lit(self.stats_open)
                .on_press(Message::StatsToggled)
                .into();

        let mut stacked = column![toggle].spacing(theme::S2);

        if self.stats_open {
            stacked = stacked.push(
                container(self.stats_readout(pool)).padding(theme::S3).style(theme::overlay_card),
            );
        }

        if pool.overflowed > 0 {
            // What frees space is named, because the obvious remedy does not
            // work: hiding a body is a draw-time skip and it keeps every slice
            // it holds. A user reading "the pool is full" and reaching for the
            // eye would see the count stay exactly where it is.
            //
            // **And there are two ways to be full, which need different
            // sentences.** The allocator never splits or merges blocks and it
            // is the bump watermark, not what is live, that fails a request --
            // so an editing session that only ever SHRINKS meshes walks the
            // watermark up while the live total falls. Thirty trims measures
            // 1.45x on the render bench. In that state "delete a body or
            // resample coarser" is advice about a problem the user does not
            // have: there is room, it is just stranded, and only a full rebuild
            // of the view gets it back.
            let fragmented = pool.vertices_watermark > (pool.vertices as u64).saturating_mul(5) / 4;
            let remedy = if fragmented {
                "the pool is fragmented by editing, not full"
            } else {
                "delete a body or resample coarser (hiding one frees nothing)"
            };
            let warning = format!(
                "MESH POOL FULL: {} bricks missing from the view\n{remedy}",
                pool.overflowed
            );
            let card = column![
                text(warning).size(theme::TEXT_SIZE_SMALL).font(theme::MONO).color(theme::ERROR)
            ]
            .spacing(theme::S2);
            // **The remedy is a button, and only in the state it answers.**
            // This used to say "reopen the file to recover it", which is advice
            // to close a document with unsaved work in order to fix a display
            // problem -- and the fix is three statements the application can do
            // in place. Offered only when the pool is FRAGMENTED: on a pool
            // that is genuinely full a rebuild is a multi-second freeze that
            // refuses exactly the same bricks again, so there the sentence
            // above is the whole answer and a button would be a trap.
            //
            // **`opaque`, but only in the state that has a button.** The
            // button captures its own bounds; the card's PADDING does not, and
            // a press that lands a few pixels off a button the banner is
            // inviting you to hit would fall straight through to the shader and
            // carve a divot out of the model behind it. That is this project's
            // own recorded gotcha, and it is why `mask_card` is wrapped.
            //
            // Only when fragmented, so the warning-without-a-button keeps
            // exactly the fall-through behaviour it has today: making a region
            // of the viewport unsculptable is a real cost, and it is worth
            // paying only where there is something to click.
            let card: Element<'_, Message> = if fragmented {
                opaque(
                    container(
                        card.push(crate::ui::tip(
                            button(text("Rebuild view").size(theme::CAPTION_SIZE))
                                .padding(theme::S1)
                                .style(theme::tool_button)
                                .on_press(Message::ViewRebuilt),
                            "Mesh every body again from its voxels",
                        )),
                    )
                    .padding(theme::S3)
                    .style(theme::overlay_card),
                )
            } else {
                container(card).padding(theme::S3).style(theme::overlay_card).into()
            };
            stacked = stacked.push(card);
        }

        if let Some(card) = &self.mask_card {
            stacked = stacked.push(self.mask_card(card));
        }

        // **Bottom right, and a `stack!` rather than a corner of the column
        // above.** The column grows downward from the top left -- stats,
        // overflow warning, mask card -- so anything appended to it lands
        // under whatever happens to be showing, which is a different place
        // every session. A second layer pinned to the opposite corner is
        // somewhere a user can learn.
        //
        // The `Fill` container does NOT capture: it is a `container`, whose
        // `mouse_interaction` is `None`, so `Stack` lets presses through to the
        // shader behind it and a drag started over empty viewport still
        // sculpts. The `Button` inside captures, and only inside its own
        // bounds. That is the rule this file records for `mask_card`, applied
        // the other way round -- see [`Self::mask_card`] and [`modal_layer`].
        let bug = container(
            crate::ui::icon_button(icon::IconName::Bug, "Report a bug")
                .drawing(crate::ui::Drawing::Chrome)
                .fitted(theme::S2)
                .on_press(Message::BugReportOpened),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::End)
        .align_y(Alignment::End)
        .padding(theme::S4);

        // **The FILL layer goes first, and that is not cosmetic.** `Stack`
        // takes its size from its base layer and lays the rest out inside it
        // (`iced_widget-0.14.2` `Stack::layout`). With the top-left column
        // first the stack was shrink-sized to that column, so this layer's
        // "bottom right" was the bottom right of a box about one button
        // across -- and the bug drew directly on top of the info toggle. One
        // button visible, wrong glyph, and nothing at all in the corner it was
        // written for.
        stack![bug, container(stacked).padding(theme::S4)].into()
    }
}
