// SPDX-License-Identifier: AGPL-3.0-only

//! Input: a pointer event and the moves batched to the frame, a key press,
//! whether a modal owns the input, the sizing gesture, and the puck. Moved
//! out of `app.rs` (issue 189).

use super::dropped_drag::Ending;
use super::part_tool::CutDrag;
use super::*;
use hani_core::mask_stroke::MaskStroke;

/// How many pointer moves are kept for the next frame before they are handled
/// without one. See [`Hani::pointer_in`].
const MOST_MOVES_KEPT: usize = 64;

/// What a press of a button on the puck, the pen or the tablet does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DeviceButtons {
    /// What it is set to.
    Act,
    /// It lights its row in Preferences, which is up.
    Light,
    /// Nothing: another card is up.
    Nothing,
}

impl Hani {
    /// A pointer event, counted into the frame being timed. A stroke is
    /// noted on both sides of it, so that the press and the release are in a
    /// stroke's frames with the moves between them. See `app/phases.rs`.
    ///
    /// **A move waits for the frame.** A mouse reports five hundred or a
    /// thousand times a second and a pen two hundred, and a frame is drawn
    /// sixty times: several moves arrive between two frames, and one move of
    /// the pointer has been seen to arrive as three events at the same place.
    /// Each used to be a whole step of a stroke: its stamps, then a remesh,
    /// then a second ray march for the ring, then the ring. Only the stamps
    /// are owed to each move. So moves are kept as they come in, and handled
    /// together by [`Hani::handle_moves`] before the next frame or before
    /// anything else is acted on, whichever is first: every move's stamps in
    /// order, and one remesh, one pick and one ring for the lot.
    pub(super) fn pointer_in(&mut self, event: PointerEvent) {
        self.phases.count(|frame| frame.events += 1);
        if matches!(event, PointerEvent::Moved { .. }) {
            self.moves.push(event);
            // Frames stop coming to a window nothing is shown of, and moves
            // may not. They are not kept without limit.
            if self.moves.len() >= MOST_MOVES_KEPT {
                self.handle_moves();
            }
            return;
        }
        if !self.moves_wait_for(&Message::Pointer(event)) {
            self.handle_moves();
        }
        self.note_a_stroke();
        self.on_pointer(event);
        self.note_a_stroke();
    }

    /// Handle the moves kept since the last frame. See [`Hani::pointer_in`].
    ///
    /// Each asks for room beside a copy being written for itself
    /// ([`Hani::on_pointer`]): a crash net may have begun since they were kept
    /// (`Hani::woken` handles no moves), and what has them handled may be a
    /// message that changes nothing, the answer of a write for one. A move
    /// with nothing held asks for none ([`Hani::only_hovers`]).
    pub(super) fn handle_moves(&mut self) {
        if self.moves.is_empty() {
            return;
        }
        let mut moves = std::mem::take(&mut self.moves);
        self.note_a_stroke();
        let last = moves.len() - 1;
        for (index, event) in moves.drain(..).enumerate() {
            self.batching = index < last;
            // The pen as it was at this move. See `app/pen.rs`.
            self.pen_at_move(index);
            self.on_pointer(event);
        }
        self.pen_after_moves();
        self.batching = false;
        // The frame's end, whatever its last move did. See `end_the_frame`.
        self.end_the_frame();
        self.note_a_stroke();
        // The allocation goes back for the next frame's moves.
        self.moves = moves;
    }

    /// Say that a stroke is down in the frame being timed.
    pub(super) fn note_a_stroke(&self) {
        if matches!(
            self.drag.map(|drag| drag.kind),
            Some(DragKind::Sculpt(..)) | Some(DragKind::Masking(_))
        ) {
            self.phases.count(|frame| frame.stroke = true);
        }
    }

    /// What a press does once it is settled what it begins: the drag held,
    /// and its first stamp laid. The tail of [`Hani::on_pointer`]'s press,
    /// and what a sketched stroke's press goes through as well, so that
    /// the two are the same (`app/sketch_stroke.rs`).
    pub(super) fn drag_begun(&mut self, button: PointerButton, kind: DragKind, position: Vec2) {
        self.drag = Some(Drag {
            button,
            kind,
            origin: position,
            // `refresh_hover` ran on the motion event that brought the
            // pointer here, so this costs a field read and no march.
            //
            // **The hover, with no fallback.** Orbiting about a point
            // MOVES the target, so an anchor off the model walks the
            // target sideways on every drag that started over empty
            // background -- measured at 68 mm from one twenty step drag
            // on a 30 mm ball, and it compounds. `None` here means
            // "turn about the target", which is what orbiting has
            // always done. [`Hani::navigation_anchor`] refuses an
            // off-model anchor for the wheel for the same reason,
            // arrived at separately and measured separately. Pinned by
            // `an_orbit_drag_that_starts_off_the_model_turns_about_the_target`.
            pivot: (kind == DragKind::Orbit).then_some(self.hover).flatten(),
        });

        let timed = self.phases.enter(phases::Phase::Edit);
        if let DragKind::Sculpt(direction, _) = kind {
            self.sculpt_to(position, direction, true);
        }
        if let DragKind::Masking(op) = kind {
            // At the press and not at its first stamp, which a press off the
            // model has none of.
            self.mask_stroke = Some(MaskStroke::new(op).reaching(self.mask_reach()));
            self.mask_to(position, true);
        }
        self.phases.leave(timed);
        self.refresh_hover(position);
        self.refresh_overlay();
    }

    /// What one puck button press does.
    ///
    /// Split out of [`Hani::drive_from_spacemouse`] so a test can press a
    /// button without a `/dev/input` node: the press queue is filled by a
    /// reader thread, and the two camera arms below are exactly the kind of
    /// code that goes wrong unobserved because nothing in CI can reach it.
    pub(super) fn run_puck_button(&mut self, action: ButtonAction) {
        // A button of the puck is taken on the frame and not as a message,
        // so it passes the guards every message meets (`update`). It is a
        // person's deed, so what a number owes is paid first, as a
        // message's deed pays it (`app/flush.rs`); and what a row of stamps
        // still owes is laid before an undo sees it (`app/rows.rs`). Before
        // either there is room made beside a copy being written: asked here
        // and not as the frame begins, since a press comes from another thread
        // and may come between.
        if action != ButtonAction::None {
            self.make_room_to_change(0);
            self.pay_what_is_owed_for_a_button();
            self.finish_owed_rows();
        }
        match action {
            ButtonAction::None => {}
            ButtonAction::Undo => self.undo(),
            ButtonAction::Redo => self.redo(),
            // Recentre and refit without losing which way the model is being
            // looked at, which is what makes this useful mid sculpt.
            //
            // **Through `frame_active`, not a fresh `framing`.** Assigning one
            // resets `voxel_size` to the 0.25 mm default and `content_radius`
            // to the hardcoded 30 mm starting ball, and both are now
            // load-bearing: the first is the zoom floor and the second is both
            // the far plane and the length of every pick ray. Measured on a
            // document resampled to 0.05, the floor went from 0.1 to 0.5 -- a
            // puck button silently making the camera five times coarser than
            // the lattice deserves, which is the precise complaint this work
            // exists to fix. On a large model the same assignment collapses
            // `far()` to well inside the geometry, so the far half of it stops
            // being drawn and stops being pickable at once. `frame_active`
            // frames the body that is actually there and refreshes the lattice
            // from the document, which is the whole job.
            ButtonAction::FrameModel => self.frame_active(),
            // Everything back to the start, roll included. This is the way out
            // of a view that has been twisted somewhere confusing.
            ButtonAction::ResetView => {
                let start = OrbitCamera::default();
                self.camera.yaw = start.yaw;
                self.camera.pitch = start.pitch;
                self.camera.roll = start.roll;
                // The angles are the reset; the framing is `frame_active`'s,
                // for the reason above.
                self.frame_active();
                self.status = "reset the view".to_string();
            }
            ButtonAction::ToggleSymmetry => {
                // Through the same gate the strip uses, and not a bare
                // `toggled`: see `toggle_mirror`. It is an entry of the
                // history, so what the gizmo moved is one before it, as the
                // guard on the messages has it for the strip and the key.
                self.disarm_gizmo(true);
                self.toggle_mirror(MirrorAxis::X);
            }
        }
    }

    /// Whether a button's row in Preferences is lit: the button was pressed
    /// there a moment ago.
    pub(super) fn puck_button_lit(&self, button: usize) -> bool {
        self.puck_button_lit_at(button, Instant::now())
    }

    /// Whether a button's row in Preferences is lit at `now`.
    pub(super) fn puck_button_lit_at(&self, button: usize, now: Instant) -> bool {
        self.preferences
            && self
                .puck_pressed
                .get(button)
                .copied()
                .flatten()
                .is_some_and(|at| super::lit_at(at, now))
    }

    /// What a button of the puck, the pen or the tablet does as it is
    /// pressed now: one answer for all of them, asked of the same list of
    /// cards as the keys and the pointer ([`Hani::modal_open`]).
    pub(super) fn device_buttons(&self) -> DeviceButtons {
        if self.preferences {
            DeviceButtons::Light
        } else if self.modal_open() {
            DeviceButtons::Nothing
        } else {
            DeviceButtons::Act
        }
    }

    /// Take the puck's presses made while a card is up: each lights its row
    /// if that is Preferences, and is nothing under another. Undoing a
    /// stroke behind a card because a button was tried is the last thing
    /// wanted of it.
    ///
    /// Before every message and not on the frame alone: the puck is read on
    /// a thread of its own, and a press made just before the message that
    /// closes the card would be found by the next frame with none up, and
    /// acted on.
    pub(super) fn take_the_pucks_presses_under_a_card(&mut self) {
        let does = self.device_buttons();
        if does == DeviceButtons::Act {
            return;
        }
        let presses = self.spacemouse.take_presses_by_button();
        if does == DeviceButtons::Light {
            let now = Instant::now();
            for (index, _) in presses.iter().enumerate().filter(|(_, presses)| **presses > 0) {
                self.puck_pressed[index] = Some(now);
            }
        }
    }

    /// Apply one frame of puck motion, and whatever its buttons asked for.
    pub(super) fn drive_from_spacemouse(&mut self, elapsed_ms: f32) {
        self.take_the_pucks_presses_under_a_card();
        if self.device_buttons() == DeviceButtons::Act {
            // Taken on the frame, and an action all the same. See
            // `app/said.rs`.
            for action in self.spacemouse.take_presses() {
                self.as_an_action(|app| app.run_puck_button(action));
            }
        }

        let motion = self.spacemouse.motion();
        let moved = self.spacemouse.config.apply(
            &motion,
            elapsed_ms,
            &mut self.camera,
            self.viewport_size.y,
        );
        if moved {
            self.publish_camera();
        }
    }

    pub(super) fn configure_spacemouse(&mut self, setting: SpaceMouseSetting) {
        let config = &mut self.spacemouse.config;
        // Whether this change should reach the disk now. A slider mid drag
        // should not: it sends a message per step, and `Save` follows on
        // release.
        let mut persist = true;
        match setting {
            SpaceMouseSetting::Mode(mode) => config.mode = mode,
            SpaceMouseSetting::Deadzone(value) => {
                config.deadzone = value;
                persist = false;
            }
            SpaceMouseSetting::PanSens(value) => {
                config.pan_sens = value;
                persist = false;
            }
            SpaceMouseSetting::ZoomSens(value) => {
                config.zoom_sens = value;
                persist = false;
            }
            SpaceMouseSetting::StaleMs(value) => {
                config.stale_ms = value.clamp(20.0, 1000.0) as u64;
                persist = false;
            }
            SpaceMouseSetting::OrbitSens(value) => {
                config.orbit_sens = value;
                persist = false;
            }
            SpaceMouseSetting::Binding(action, source) => {
                let invert = config.binding(action).invert;
                config.set_binding(action, AxisBinding { source, invert });
            }
            SpaceMouseSetting::Invert(action, invert) => {
                let source = config.binding(action).source;
                config.set_binding(action, AxisBinding { source, invert });
            }
            SpaceMouseSetting::Button(index, action) => {
                if let Some(slot) = config.buttons.get_mut(index) {
                    *slot = action;
                }
            }
            SpaceMouseSetting::InvertAll => config.invert_all(),
            SpaceMouseSetting::Reset => *config = SpaceMouseConfig::default(),
            SpaceMouseSetting::Save => {}
        }
        if persist && let Err(why) = self.spacemouse.config.save(&self.places) {
            self.status = format!("the SpaceMouse settings were not kept: {why}");
        }
    }

    /// Whether a modal card is up, and therefore owns the input.
    ///
    /// One list, read by both halves of the guard: `on_key` for the keyboard
    /// and `on_pointer` for the pointer. Before this existed the pointer had
    /// its own inline pair of checks and the keyboard had none at all, so
    /// `ctrl+Z` under the unsaved-work prompt changed the very volume the
    /// prompt was asking about, `x` flipped a mirror plane behind the card,
    /// and `1`-`6` swapped the brush. The bug-report dialog was in neither
    /// list, so a press beside its card sculpted.
    ///
    /// # Adding to this list is not automatically right
    ///
    /// It answers "is the document unreachable right now", and every card here
    /// is a question the user must answer before anything else happens.
    ///
    /// **This comment used to say that the split preview belonged in the
    /// keyboard guard and NOT the pointer one, and that whoever added it should
    /// split this function in two.** That was written against a split preview
    /// whose gesture was dragging a plane across the model. The split that
    /// landed is split by loose parts, and its card is a question with two
    /// buttons and no gesture at all, so it belongs in both guards and the
    /// function stays one list.
    ///
    /// The warning still stands for whatever modeless overlay does eventually
    /// take the pointer: **split this function in two at that point rather than
    /// widening it and quietly killing the drag.**
    pub(super) fn modal_open(&self) -> bool {
        self.welcome
            || self.preferences
            || self.shortcuts
            // See `app/help.rs`.
            || self.help.open
            // See `app/about.rs`.
            || self.about_open
            // See `app/shelf.rs`.
            || self.shelf.open
            || self.shelf.asks()
            // See `app/snip.rs`.
            || self.snipping()
            || self.confirm.is_some()
            // See `app/close_waits.rs`.
            || self.offers_to_close()
            || self.orient_prompt.is_some()
            || self.bug_report.is_some()
            || self.pending_delete.is_some()
            || self.pending_merge.is_some()
            || self.pending_split.is_some()
            // See `app/designer.rs`.
            || self.painting.designer.is_some()
    }

    /// What a key press means, now that nothing in the widget tree wanted it.
    ///
    /// The decode itself is `viewport::shortcut`, which is a pure function of
    /// the key and its modifiers so that it can be tested without a window,
    /// this is the half that needs the application, and it exists so that
    /// there is exactly one place where a key turns into a change.
    pub(super) fn on_key(
        &mut self,
        key: iced::keyboard::Key,
        modifiers: iced::keyboard::Modifiers,
    ) -> Task<Message> {
        match key {
            // Escape is the one key a modal must still see, so it sits above
            // the guard: it is how the unsaved-work prompt is cancelled and
            // the orientation prompt declined. It does NOT dismiss the bug
            // report, and that is on purpose -- the card holds a description
            // the user typed, and throwing it away on a stray Escape is the
            // same class of loss the confirm prompt exists to prevent.
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape) => {
                // A snip being chosen, over everything. See `app/snip.rs`.
                if self.snip_escaped() {
                    return Task::none();
                }
                // A close that waits for a save, over the rest.
                if self.close_offer_escaped() {
                    return Task::none();
                }
                // The welcome screen first, and unlike the bug report it DOES
                // go on Escape: it holds nothing the user typed, so there is
                // nothing to lose by dismissing it, and a modal with no
                // keyboard exit is the one thing worse than no modal.
                if self.welcome {
                    self.welcome = false;
                    return Task::none();
                }
                // Of two cards that are open, the one that is drawn: this is
                // the order of `view` in `app/panel.rs`. The keys first,
                // which hold nothing typed either.
                if std::mem::take(&mut self.shortcuts) {
                    return Task::none();
                }
                // Help, as those. See `app/help.rs`.
                if self.help_escaped() {
                    return Task::none();
                }
                // About, as those. See `app/about.rs`.
                if self.about_escaped() {
                    return Task::none();
                }
                // A taken name: back to it, which writes nothing. It is over
                // the browser's card, which is next. See `app/shelf.rs`.
                if self.shelf.asks() {
                    return self.shelf_changed(crate::message::ShelfMessage::NameAgain);
                }
                if self.shelf_escaped() {
                    return Task::none();
                }
                // Preferences, under those two.
                if std::mem::take(&mut self.preferences) {
                    return Task::none();
                }
                self.update(Message::MenuClosed)
            }
            iced::keyboard::Key::Character(character) => {
                // THE keyboard modal guard. Everything a shortcut can reach --
                // undo, the mirror planes, the brush numbers -- edits the
                // document or the tool behind a card that is asking about it.
                if self.modal_open() {
                    return Task::none();
                }
                let Some(message) = crate::viewport::shortcut(
                    character.as_str(),
                    modifiers.command(),
                    modifiers.shift(),
                    modifiers.alt(),
                ) else {
                    return Task::none();
                };
                // A key that means nothing in the open mode does nothing: W
                // is Transform's, C is Sculpt's cut and Transform's Part.
                // See `app/workspace.rs`.
                let message = self.desk.now.key_in(message);
                if !self.desk.now.allows(&message) {
                    return Task::none();
                }
                // One level of recursion and never more: `shortcut` returns
                // ordinary messages and cannot return another `KeyPressed`.
                self.update(message)
            }
            // Tab: back to the workspace before this one, the one key that
            // makes Sculpt and Paint and Sculpt again a flick. Under a card
            // it does nothing, as every shortcut does.
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab)
                if !self.modal_open() && !modifiers.command() =>
            {
                self.update(Message::WorkspaceBack)
            }
            // Enter and Backspace: the sketch's, while one is drawn or up,
            // and nobody's otherwise. Under a card they do nothing, as every
            // shortcut does. See `app/sketching.rs`.
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)
                if !self.modal_open() && self.sketch.sketcher.is_up() =>
            {
                self.sketch_entered();
                Task::none()
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Backspace)
                if !self.modal_open() && self.sketch.sketcher.is_up() =>
            {
                self.sketch_backspaced();
                Task::none()
            }
            // Space: the tool's card at the pointer. See `app/at_pointer.rs`.
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Space) => {
                self.on_space(modifiers)
            }
            iced::keyboard::Key::Named(_) | iced::keyboard::Key::Unidentified => Task::none(),
        }
    }

    /// Whether `event` is a move of the pointer with no stroke and no other
    /// drag under way, or of a pen over the screen that comes as a finger not
    /// down. It lights and points, and changes nothing of the document, so it
    /// does not wait for a save to be down (issue 702).
    pub(super) fn only_hovers(&self, event: &PointerEvent) -> bool {
        let nothing_down = match event {
            PointerEvent::Moved { .. } => true,
            PointerEvent::Touch { phase: crate::message::TouchPhase::Moved, .. } => {
                !self.touches.any()
            }
            _ => false,
        };
        nothing_down && self.drag.is_none()
    }

    pub(super) fn on_pointer(&mut self, event: PointerEvent) {
        if !self.only_hovers(&event) {
            self.make_room_to_change(0);
        }
        // Fingers become the mouse's events, or the view's: `app/touch.rs`.
        if let PointerEvent::Touch { finger, phase, position, size } = event {
            self.touched(finger, phase, Vec2::new(position.x, position.y), size);
            return;
        }
        // While a modal prompt is up, the pointer belongs to it. The scrim in
        // `view` now genuinely swallows presses -- it is wrapped in
        // `iced::widget::opaque`, which captures them, where the bare styled
        // container it used to be forwarded every one -- and this is the other
        // half of that guarantee, because the viewport is a shader widget that
        // sees events wherever the cursor is. Both halves or neither: without
        // this a press behind the card would sculpt into a document the user
        // is about to discard, into a model they are about to turn, or into
        // the very state a bug report is describing.
        if self.modal_open() {
            // ...but a row picked up before the card went up has to be put
            // down, or the list stays armed and the NEXT press in the panel
            // arrives with a drag already in flight. Dropped rather than
            // performed: a move committed from behind a scrim is exactly the
            // edit this guard exists to refuse.
            if matches!(event, PointerEvent::Released { .. }) {
                self.row_drag = None;
            }
            return;
        }
        self.last_activity = Instant::now();
        match event {
            // Taken off at the top of this function.
            PointerEvent::Touch { .. } => {}
            PointerEvent::Modifiers { shift, control, alt } => {
                self.shift = shift;
                self.control = control;
                self.alt = alt;
                // Both change what a press would do, so the ring has to say so
                // before the press rather than after.
                self.refresh_overlay();
            }
            PointerEvent::Pressed { button, position, size } => {
                self.viewport_size = Vec2::new(size.x, size.y);
                let position = Vec2::new(position.x, position.y);
                self.cursor = Some(position);

                // **A second button down during a live transform abandons it.**
                //
                // There was no `self.drag.is_some()` guard here, so a right or
                // middle press assigned an Orbit or Pan drag straight over a
                // live `Transforming` one while `gizmo.grabbed` and the partial
                // `placement` survived. The right release then took the Orbit
                // arm, so the Transforming arm never ran and the left release
                // found no drag at all: the handle stayed lit, the preview box
                // went on drawing, and the gizmo visibly floated away from its
                // body.
                //
                // The abandoned gesture was not merely cosmetic. It is not
                // committed by the next `disarm_gizmo` -- that pushes the
                // pre-arm base against whatever the document already holds --
                // but by the NEXT gizmo drag's release, because that press
                // latches `pinned = placement` and adopts the stray placement
                // as its starting point.
                //
                // Cancelled exactly as Escape cancels, rather than ignoring the
                // press: ignoring it leaves the user in a modal drag with no
                // exit that anything on screen tells them about.
                if self.drag.is_some_and(|drag| {
                    drag.button != button && matches!(drag.kind, DragKind::Transforming(_))
                }) {
                    self.end_the_drag(Ending::Abandoned);
                    return;
                }

                // A second button, or a second finger, while the sketch's
                // or the ring's button is down does nothing: the release of
                // the first is still to come, and does what it was drawn
                // for. See `app/sketching.rs`.
                if self.drag.is_some_and(|drag| {
                    drag.button != button && matches!(drag.kind, DragKind::Cutting(..))
                }) {
                    return;
                }
                // One button is the drag's, so a press ends the drag there
                // is, before anything the press does. See
                // `app/dropped_drag.rs`.
                self.end_the_drag(Ending::Dropped);
                // And what a stroke let go still owes is laid. The press of
                // a finger held is made on the frame, and a tap's as it
                // lifts, and both of those let it wait. See `app/rows.rs`.
                self.finish_owed_rows();

                // An open menu swallows the next press: closing it is what the
                // click was for, and sculpting as well would be a surprise.
                if self.menu.take().is_some()
                    || self.top_menu.take().is_some()
                    || self.cube_menu.take().is_some()
                    || self.close_palette()
                {
                    return;
                }
                // A press that begins something: the prompt comes back over
                // what the last action said. Not one that only moves the
                // view: the right and middle buttons, and the cube. See
                // `app/said.rs`.
                if button == PointerButton::Left
                    && navcube::pick(&self.camera, self.viewport_size, position).is_none()
                {
                    self.unsay_at_a_press();
                }

                // A click while a measurement is being taken is one of its
                // two points, and not a stroke. See `app/measure.rs`.
                if self.measure_press(button, position) {
                    return;
                }
                // A press while the bodies are apart picks one. See
                // `app/explode.rs`.
                if self.explode_pressed(button, position) {
                    return;
                }
                // A press with the revolve's axis up draws its profile, a
                // sketch. See `app/revolve.rs`.
                if self.revolve_pressed(button, position) {
                    return;
                }

                // A press on the navigation cube belongs to the cube. Checked
                // before anything else, or clicking it would also carve a divot
                // out of the model behind it.
                //
                // Both buttons are taken, not just the left one. A right press
                // that fell through would start an orbit on the cube, and the
                // cube's own menu is what a right click there is for.
                if let Some(part) = navcube::pick(&self.camera, self.viewport_size, position) {
                    match button {
                        PointerButton::Left => self.fly_to(part),
                        PointerButton::Right => {
                            // Faces only. An edge or a corner points along no
                            // axis, and a quarter turn is the only kind of
                            // re-orientation offered, so there is nothing the
                            // menu could truthfully offer for one.
                            if part.extremes == 1
                                && let Some(facing) = hani_core::Facing::nearest(part.direction)
                            {
                                self.cube_menu = Some(CubeMenu { at: position, facing });
                            }
                        }
                        PointerButton::Middle => {}
                    }
                    return;
                }

                // **Before every other left-press rule, and bounds-checked
                // before it may claim anything.** ONLY BOUNDS-CHECKED EVENTS
                // MAY CAPTURE: `gizmo::pick` returns `None` for anything
                // outside the gizmo's own disc, so a press on the model still
                // reaches the sculpt below. It sits above the tool match rather
                // than inside `Tool::Transform`'s arm so that the gizmo is
                // reachable while the pointer is over another body -- selecting
                // a different body out from under an armed gizmo is exactly the
                // surprise the press ordering exists to remove.
                //
                // A held resize still outranks it, which is the precedence the
                // press dispatch below already settled between sizing and the
                // cut: a resize whose press turned into something else is the
                // worse of the two surprises, and the pointer belongs to that
                // gesture whether or not a button is down.
                if button == PointerButton::Left
                    && !self.sizing_heeded()
                    && let Some(gizmo) = self.gizmo
                    && let Some(handle) =
                        gizmo::pick(&self.camera, self.viewport_size, &gizmo, position)
                {
                    if let Some(live) = &mut self.gizmo {
                        // Latched at the press: `drag` is absolute from this
                        // pixel and measures about the placement as it stands
                        // now, so both have to be held for the whole gesture.
                        live.pinned = live.placement;
                        live.grabbed = Some(handle);
                    }
                    self.drag = Some(Drag {
                        button,
                        kind: DragKind::Transforming(handle),
                        origin: position,
                        pivot: None,
                    });
                    self.refresh_gizmo();
                    return;
                }

                let kind = match button {
                    // Left sculpts -- unless a hold-and-drag resize is in
                    // progress, in which case the pointer belongs to that
                    // gesture and a press must not lay down a stroke.
                    //
                    // **This now outranks an armed cut, where it used to lose
                    // to one.** The cut and the mask collapsed into one match
                    // when `cut_armed` became a `Tool`, and the merged arm takes
                    // MASK's precedence rather than the cut's: a destructive
                    // one-shot may reasonably outrank a resize, an ongoing paint
                    // may not, and a resize whose press turned into a stroke is
                    // the worse of the two surprises.
                    // Only while the tool in hand takes it (`sizing_heeded`).
                    PointerButton::Left if self.sizing_heeded() => DragKind::Sizing,
                    PointerButton::Left => match self.tool {
                        // The mode was chosen deliberately and the next left
                        // drag is the line, not a stroke.
                        Tool::Cut | Tool::Part => {
                            // What the release does is settled here, by the
                            // tool in hand now, and not by whatever a key has
                            // put in hand by then. See `part_tool::CutDrag`.
                            let what = self.cut_drag();
                            // The middle of a ring (`app/ring_cut.rs`), or a
                            // point of the sketch (`app/sketching.rs`).
                            if what == CutDrag::Ring {
                                self.ring_pressed(position);
                            } else {
                                self.sketch_pressed(position, what);
                            }
                            DragKind::Cutting(what, self.begun_now())
                        }
                        // Deliberately does NOT pick: masking paints the ACTIVE
                        // body, and a press that silently moved the target
                        // mid-mask would paint protection onto a body the user
                        // was not looking at. `refresh_hover` puts the ring on
                        // the active body while this tool is live, for the same
                        // reason and so that the two agree.
                        //
                        // With a shape chosen on the mask's strip, the drag
                        // is a point of the sketch instead (issue 388). See
                        // `app/sketch_mask.rs`.
                        Tool::Mask if self.sketch.settings.mask_shape.is_some() => {
                            self.sketch_pressed(position, CutDrag::Mask);
                            DragKind::Cutting(CutDrag::Mask, self.begun_now())
                        }
                        Tool::Mask => DragKind::Masking(self.mask_op()),
                        // With a shape chosen on the brush's Stroke strip,
                        // the drag is a point of the sketch the brush is
                        // then laid along (issue 390). See
                        // `app/sketch_stroke.rs`.
                        Tool::Sculpt if self.stroke_sketches() => {
                            self.sketch_pressed(position, CutDrag::Stroke);
                            DragKind::Cutting(CutDrag::Stroke, self.begun_now())
                        }
                        Tool::Sculpt => self.sculpt_press(position, self.begun_now()),
                        // Nothing in hand, Print's: the left drag moves the
                        // camera as the right does (issue 270, piece 3c).
                        Tool::Look if self.shift => DragKind::Pan,
                        Tool::Look => DragKind::Orbit,
                        // The press missed every handle -- the gizmo claims its
                        // own above. Choosing a body is the useful thing left,
                        // and it re-arms on the new one, which is what makes
                        // "move this one now" one press rather than three.
                        Tool::Transform => {
                            let chosen = self.pick(position).map(|(body, _)| body);
                            match chosen {
                                Some(body) if body != self.doc.active() => {
                                    self.disarm_gizmo(true);
                                    // See `app/group_gizmo.rs`.
                                    self.body_picked();
                                    self.select_body(body);
                                    if let Err(why) = self.arm_gizmo() {
                                        self.status = why;
                                        self.tool = Tool::Sculpt;
                                    }
                                    DragKind::Selecting
                                }
                                _ => DragKind::Refused,
                            }
                        }
                    },
                    // Right and middle move the camera. Shift slides instead of
                    // turning.
                    PointerButton::Right | PointerButton::Middle => {
                        if self.shift {
                            DragKind::Pan
                        } else {
                            DragKind::Orbit
                        }
                    }
                };
                self.drag_begun(button, kind, position);
            }
            PointerEvent::Released { button } => {
                // **The one commit path for a row drag**, and it is the global
                // release rather than the row's own `on_release`: a row only
                // sees a release while the pointer is still over it, so a drag
                // that ended anywhere else would leave the list armed. See
                // `RowDrag`.
                if button == PointerButton::Left {
                    self.finish_row_drag();
                }
                // Only the drag's own button, and only a drag still held:
                // one ended already has nothing more to do. See
                // `app/dropped_drag.rs`.
                if self.drag.is_some_and(|drag| drag.button == button) {
                    self.end_the_drag(Ending::Released);
                }
                self.refresh_overlay();
            }
            PointerEvent::Moved { position, size } => {
                self.viewport_size = Vec2::new(size.x, size.y);
                let position = Vec2::new(position.x, position.y);
                let delta = self.cursor.map(|previous| position - previous).unwrap_or(Vec2::ZERO);
                self.cursor = Some(position);
                // The loose end of a measurement follows the pointer.
                self.measure_hover(position);
                // The sketch's line, button down or up: a Polyline's next
                // point, a knot held, the revolve's profile. See
                // `app/sketching.rs`.
                self.sketch_moved(position);

                // A held sizing key owns the pointer whether or not a button
                // is down, so this comes before the drag cases; while the
                // tool in hand refuses it, the move goes on to them.
                if self.apply_sizing(position) {
                    self.refresh_overlay();
                    return;
                }

                // The gizmo's hover, whether or not a button is down: it is
                // what says which handle a press would take, and it is a
                // handful of projections rather than a raycast.
                if let Some(gizmo) = self.gizmo {
                    let hovered = (self.drag.is_none())
                        .then(|| gizmo::pick(&self.camera, self.viewport_size, &gizmo, position))
                        .flatten();
                    if let Some(live) = &mut self.gizmo
                        && live.hovered != hovered
                    {
                        live.hovered = hovered;
                        self.refresh_gizmo();
                    }
                }

                match self.drag.map(|drag| drag.kind) {
                    Some(DragKind::Transforming(handle)) => {
                        self.transform_to(handle, position);
                        // Nothing else on this event: a gizmo drag owns the
                        // pointer, and the brush ring under it would be a ring
                        // on a surface that is about to move.
                        return;
                    }
                    Some(DragKind::Sculpt(direction, _)) => {
                        let timed = self.phases.enter(phases::Phase::Edit);
                        self.sculpt_to(position, direction, false);
                        self.phases.leave(timed);
                    }
                    Some(DragKind::Masking(_)) => {
                        let timed = self.phases.enter(phases::Phase::Edit);
                        self.mask_to(position, false);
                        self.phases.leave(timed);
                    }
                    Some(DragKind::Orbit) => {
                        // About the surface the press landed on, so turning to
                        // look at the other side of a detail keeps the detail
                        // on screen instead of swinging it out of frame.
                        //
                        // **The fallback is the TARGET**, which is what
                        // orbiting has always turned about. An anchor off the
                        // model would put the pivot wherever the cursor
                        // happened to be over empty background, and since
                        // orbiting about it moves the target, every drag that
                        // started off the model would walk the target sideways
                        // for no benefit at all.
                        match self.drag.and_then(|drag| drag.pivot) {
                            Some(pivot) => self.camera.orbit_about(delta, pivot),
                            None => self.camera.orbit(delta),
                        }
                        self.publish_camera();
                    }
                    Some(DragKind::Pan) => {
                        self.camera.pan(delta, self.viewport_size.y);
                        self.publish_camera();
                    }
                    // A ring's radius. See `app/ring_cut.rs`.
                    Some(DragKind::Cutting(CutDrag::Ring, _)) => self.ring_moved(position),
                    // The sketch followed the pointer above, before a size
                    // being set could take the move. The model is not touched
                    // until the sketch is applied.
                    Some(DragKind::Cutting(..))
                    | Some(DragKind::Sizing)
                    | Some(DragKind::Selecting)
                    | Some(DragKind::Refused)
                    | None => {}
                }

                // Over the cube: light the part under the pointer, and draw no
                // brush ring, because a press there will not sculpt.
                let over_cube = navcube::pick(&self.camera, self.viewport_size, position);
                if over_cube != self.cube_hover {
                    self.cube_hover = over_cube;
                    self.refresh_cube();
                }
                if over_cube.is_some() {
                    self.hover = None;
                    self.hover_body = None;
                    self.refresh_overlay();
                    return;
                }

                // The ring follows the pointer, and the surface under it moves
                // as a stroke cuts into it.
                self.refresh_hover(position);
                self.refresh_overlay();
            }
            PointerEvent::Scrolled { amount, position, size } => {
                self.viewport_size = Vec2::new(size.x, size.y);
                let position = Vec2::new(position.x, position.y);
                // The anchor rule lives in `navigation_anchor`, and it is the
                // whole of the fix for "I cannot zoom in to work on a detail"
                // and for the drift that fixing it originally introduced.
                let factor = OrbitCamera::zoom_factor(amount);
                let anchor = self.navigation_anchor(factor);
                self.camera.zoom_by_about(factor, anchor);
                self.publish_camera();
                // The ring is pushed onto the surface it sits over and the
                // pick that placed it was taken at the old camera, so a zoom
                // leaves it stale. Cheap, and only on a real wheel notch.
                self.refresh_hover(position);
                self.refresh_overlay();
            }
        }
    }
}
