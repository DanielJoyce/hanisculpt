// SPDX-License-Identifier: AGPL-3.0-only

//! LAYERS, on the Paint mode's Layers tab: the active body's stack of paint
//! layers. Stage 1 of `docs/PAINT-RACK.md`; the stack itself is
//! [`hani_core::paint::layers`].
//!
//! Strokes go to the active layer. A layer that is hidden or locked takes
//! no paint, and the status line says so. Every change to the stack is one
//! undo entry holding the whole stack before it; a drag of a layer's
//! opacity, or its name typed, is one entry however many messages it is,
//! by [`hani_core::History::revision`].

use crate::ui::Spec;
use hani_core::paint::growth::PaintChange;
use hani_core::paint::layers::{Blend, Holds, LayerId, LayerMeta};
use hani_core::{Change, Entry, NodeId};
use iced::widget::{button, checkbox, column, pick_list, row, text, text_input};
use iced::{Alignment, Element, Length};

use super::status::Status;
use super::{BodyInHand, Hani};
use crate::app::PanelSection;
use crate::icon;
use crate::message::Message;
use crate::theme;
use crate::ui::Field;

/// A layer's opacity.
const OPACITY_SPEC: Spec = Spec::share(0.0..=1.0);

/// A gesture on one layer that is one undo entry however many messages it
/// takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Gesture {
    Opacity,
    Name,
}

/// The gesture under way, if any: on which body's which layer, and the
/// history's revision when its entry was pushed. While the history has
/// not moved, the next message of the same gesture adds no entry.
#[derive(Debug, Default)]
pub(super) struct LayersHeld {
    going: Option<(NodeId, LayerId, Gesture, u64)>,
}

/// What a change to the stack keeps for its undo: the least that puts it
/// back. Keeping the whole stack for every change cost a clone of every
/// layer's paint at each step of an opacity drag, and a few coats kept
/// whole outgrew the history's budget.
#[derive(Debug)]
pub(super) enum Before {
    /// Layers were only added: their ids, and the layer active before.
    Added(Vec<LayerMeta>, LayerId),
    /// Only settings or order changed.
    Settings(Vec<LayerMeta>, LayerId),
    /// Paint was merged or thrown away: the whole stack.
    Whole(Box<hani_core::paint::layers::LayerState>),
}

/// What a paint of the rack asks of its layer's metal: none, a metallic
/// paint's flakes, or chrome (`LayerMeta::metal` and `LayerMeta::chrome`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Metal {
    No,
    Flakes,
    Chrome,
}

impl Metal {
    /// What a layer is.
    pub(super) fn of(meta: &LayerMeta) -> Self {
        match (meta.metal, meta.chrome) {
            (false, _) => Metal::No,
            (true, false) => Metal::Flakes,
            (true, true) => Metal::Chrome,
        }
    }
}

/// Why Metal and Chrome are greyed on a Varnish layer, on hover.
const VARNISH_IS_ITS_FINISH: &str = "A varnish layer's metal is its finish's";
/// Why Chrome is greyed on a layer that is no metal.
const NO_METAL_TO_MIRROR: &str = "Only a metal is a mirror: turn Metal on";

/// A change to the active body's layers of paint.
/// Each names a layer by its place in the stack, bottom being 0.
#[derive(Debug, Clone, PartialEq)]
pub enum LayersMessage {
    /// A new layer over the active one.
    Added,
    /// Paint on this one.
    Chosen(usize),
    Shown(usize),
    Locked(usize),
    Blended(usize, hani_core::paint::layers::Blend),
    Opacity(usize, f32),
    /// Whether the layer's paint is metal, and whether that metal is
    /// chrome (issue 270, piece 4). Chrome is nothing without metal: metal
    /// put off puts chrome off with it.
    Metal(usize, bool),
    Chrome(usize, bool),
    Renamed(usize, String),
    /// One place up the stack, or down.
    Raised(usize),
    Lowered(usize),
    /// A copy over it, made active.
    Duplicated(usize),
    MergedDown(usize),
    Deleted(usize),
    /// Every layer into one.
    Flattened,
}

impl Hani {
    /// What `before` should be for a change of this kind, now.
    fn before(&self, whole: bool) -> Before {
        let layers = self.doc.active_volume().layers();
        if whole {
            Before::Whole(Box::new(self.doc.active_volume().layer_state()))
        } else {
            Before::Settings(layers.metas(), layers.active_id())
        }
    }

    pub(super) fn layers_changed(&mut self, message: LayersMessage) {
        let body = self.doc.active();
        let metas = self.doc.active_volume().layers().metas();
        // A setting set to what it is changes nothing: no undo entry, and
        // the document is not marked changed.
        let set = set_by(&message, &metas);
        if set.as_ref().is_some_and(|(at, meta)| metas[*at] == *meta) {
            return;
        }
        // The menu offers none of these; a layer painted while it is open is
        // still asked.
        if let Some((at, meta)) = &set
            && !metas[*at]
                .blends(self.doc.active_volume().layer_is_painted(*at))
                .contains(&meta.blend)
        {
            self.status = Status::refused(match metas[*at].holds() {
                Holds::Colour => "a layer with paint on it cannot be made a Varnish".to_string(),
                Holds::Finish => "a Varnish layer with a finish on it stays one".to_string(),
            });
            return;
        }
        let before = match message {
            LayersMessage::Added | LayersMessage::Duplicated(_) => {
                let layers = self.doc.active_volume().layers();
                Before::Added(layers.metas(), layers.active_id())
            }
            LayersMessage::MergedDown(_) | LayersMessage::Deleted(_) | LayersMessage::Flattened => {
                self.before(true)
            }
            _ => self.before(false),
        };
        let len = metas.len();
        // What the change would add to the document, asked before it is
        // made (issue 557, `app/ceiling.rs`). A layer settled or put
        // together by a blend can compose more than it did; a merge, a
        // delete and a flatten bring the charge down or keep it.
        if let Some((what, change)) = layer_growth(&message, set.as_ref())
            && self.no_room_to_paint(what, &change)
        {
            return;
        }
        let mut gesture = None;
        let status: Option<String> = {
            let volume = self.doc.active_volume_mut();
            match message {
                LayersMessage::Added => {
                    let name = format!("Layer {}", len + 1);
                    match volume.add_layer(name.clone(), Blend::Normal) {
                        Some(_) => Some(format!("added {name}")),
                        None => {
                            self.status = Status::refused(format!(
                                "a body holds {} layers at most",
                                hani_core::paint::layers::MAX_LAYERS
                            ));
                            return;
                        }
                    }
                }
                LayersMessage::Chosen(index) => {
                    // Not an edit: which layer is active is where the brush
                    // goes, as which body is active is. A Varnish layer
                    // chosen puts the varnish in hand, its finish COATS'.
                    let varnish = metas.get(index).is_some_and(|meta| meta.blend == Blend::Varnish);
                    volume.set_active_layer(index);
                    self.painting.varnish = varnish;
                    return;
                }
                // The same road for every setting: one undo entry, the bricks
                // put together again, and no refusal on a locked layer, since
                // the lock is its paint's (issue 270, piece 4).
                LayersMessage::Shown(_)
                | LayersMessage::Locked(_)
                | LayersMessage::Blended(..)
                | LayersMessage::Opacity(..)
                | LayersMessage::Metal(..)
                | LayersMessage::Chrome(..)
                | LayersMessage::Renamed(..) => {
                    let Some((index, meta)) = set else { return };
                    gesture = match message {
                        LayersMessage::Opacity(..) => Some((meta.id, Gesture::Opacity)),
                        LayersMessage::Renamed(..) => Some((meta.id, Gesture::Name)),
                        _ => None,
                    };
                    volume.set_layer_meta(index, meta);
                    None
                }
                LayersMessage::Raised(index) => {
                    if index + 1 >= len {
                        return;
                    }
                    volume.reorder_layer(index, index + 1);
                    None
                }
                LayersMessage::Lowered(index) => {
                    if index == 0 || index >= len {
                        return;
                    }
                    volume.reorder_layer(index, index - 1);
                    None
                }
                LayersMessage::Duplicated(index) => {
                    if volume.duplicate_layer(index).is_none() {
                        self.status = Status::refused(format!(
                            "a body holds {} layers at most",
                            hani_core::paint::layers::MAX_LAYERS
                        ));
                        return;
                    }
                    Some("duplicated the layer".to_string())
                }
                LayersMessage::MergedDown(index) => {
                    if index == 0 || index >= len {
                        return;
                    }
                    use hani_core::paint::layers::{MergeRefused, Merged};
                    let said = match volume.merge_layer_down(index) {
                        Ok(Merged::Whole) => "merged the layer down",
                        Ok(Merged::TintKept) => {
                            "merged the tint into the metal under it; what lay off the metal \
                             stays on its layer"
                        }
                        Err(why) => {
                            self.status = Status::refused(match why {
                                MergeRefused::Varnish => {
                                    "a varnish does not merge with another layer"
                                }
                                MergeRefused::Finishes => {
                                    "a layer holds one finish: plain, metal and chrome do not merge"
                                }
                                MergeRefused::Unseen => {
                                    "a hidden layer, or one at no opacity, does not merge: show it \
                                     first"
                                }
                            }
                            .to_string());
                            return;
                        }
                    };
                    Some(said.to_string())
                }
                LayersMessage::Deleted(index) => {
                    if index >= len {
                        return;
                    }
                    volume.delete_layer(index);
                    Some(if len == 1 {
                        "emptied the layer".to_string()
                    } else {
                        "deleted the layer".to_string()
                    })
                }
                LayersMessage::Flattened => {
                    if len == 1 {
                        return;
                    }
                    match volume.flatten_layers() {
                        Ok(()) => Some("flattened the layers".to_string()),
                        Err(hani_core::paint::flatten::TooManyLayers(needed)) => {
                            self.status = Status::refused(format!(
                                "a flatten would need {needed} layers, more than {}: delete a \
                                 hidden varnish first",
                                hani_core::paint::layers::MAX_LAYERS
                            ));
                            return;
                        }
                    }
                }
            }
        };
        let name = status.clone().unwrap_or_else(|| "changed a layer's settings".to_string());
        if let Some(status) = status {
            self.status = Status::told(status);
        }
        self.push_layers_entry(body, before, gesture, &name);
        self.remesh_dirty();
    }

    /// The body and layer a stroke goes to, and whether that is a Varnish
    /// layer: asked before every message (`Hani::update_once`), for
    /// [`Hani::varnish_follows_the_layer`] after it.
    pub(super) fn layer_in_hand(&self) -> (hani_core::NodeId, LayerId, bool) {
        let layers = self.doc.active_volume().layers();
        (self.doc.active(), layers.active_id(), self.on_a_varnish_layer())
    }

    /// After every message: if another layer is now where a stroke goes, or
    /// that layer was made or unmade a Varnish layer, a varnish is in hand on
    /// a Varnish layer and not on any other. What leaves it be (a setting of
    /// the same layer) leaves the varnish in hand as it was, so one taken up
    /// while erasing stays. Found in review: an undo took away the Varnish
    /// layer a varnish had made and left the varnish in hand, so that Paint
    /// made a new one. It was asked by each change to the layers and by an
    /// undo and a redo, and not by a change of body, which has layers of its
    /// own (issue 339): now it is asked once, for whatever changed it.
    pub(super) fn varnish_follows_the_layer(&mut self, was: (hani_core::NodeId, LayerId, bool)) {
        let now = self.layer_in_hand();
        if now != was {
            self.painting.varnish = now.2;
        }
    }

    /// Put what undoes a change to the stack on the history, unless the
    /// change is the next message of a gesture already there; and mark the
    /// document changed. Every change to the layers that is kept in the
    /// file comes this way: a blend, an opacity, a name, the eye, the lock,
    /// metal and chrome, a layer added, duplicated, moved, merged, deleted
    /// or flattened, the layer a paint taken up makes, a coat's. Which layer
    /// is active does not (`LayersMessage::Chosen` returns first): it is
    /// where the brush goes, as which body is active is. Until the review
    /// of pull request 354 none of these marked the document, so a change
    /// to the layers alone did not ask before quitting.
    ///
    /// After the change's own line on the status bar, which one that lets a
    /// deleted body go writes over ([`Hani::record_history`]).
    pub(super) fn push_layers_entry(
        &mut self,
        body: NodeId,
        before: Before,
        gesture: Option<(LayerId, Gesture)>,
        name: &str,
    ) {
        self.unsaved = true;
        let revision = self.history.revision();
        let going = gesture.map(|(layer, kind)| (body, layer, kind));
        if let (Some((body, layer, kind)), Some((was_body, was_layer, was_kind, at))) =
            (going, self.painting.layers.going)
            && (body, layer, kind) == (was_body, was_layer, was_kind)
            && at == revision
        {
            return;
        }
        let change = match before {
            Before::Whole(state) => Change::Layers { body, state },
            Before::Settings(metas, active) => Change::LayerSettings { body, metas, active },
            Before::Added(had, active) => {
                // Of `body`, which another may have been chosen over since a
                // coat was begun on it (`app/coats.rs`).
                let now = self.doc.volume(body).map(|volume| volume.layers().metas());
                let ids = now
                    .into_iter()
                    .flatten()
                    .filter(|meta| !had.iter().any(|was| was.id == meta.id))
                    .map(|meta| meta.id)
                    .collect();
                Change::LayersAdded { body, ids, active }
            }
        };
        self.commit(Entry::new(vec![change]), BodyInHand::Stays, name);
        self.painting.layers.going =
            going.map(|(body, layer, kind)| (body, layer, kind, self.history.revision()));
    }

    /// The layer follows the brush: give the active layer the blend the
    /// brush in hand wants ([`Hani::blend_in_hand`]), when a way of
    /// painting, a touch or a paint of the rack is chosen. Paint covers and
    /// wants a Normal layer, Glaze tints and wants a Glaze layer, a wash's
    /// and a contrast's touch want their own, and Erase wants nothing and
    /// takes paint off whatever layer is active.
    ///
    /// Nothing is done when the layer has that blend already. `name` names
    /// a new layer, the blend's own name if none is given. `metal`, when
    /// given, is asked of the layer as well: a paint of the rack is
    /// metallic, chrome or neither; a touch or a way of painting leaves a
    /// metal layer be. True where it was refused, as
    /// [`Hani::suit_the_layer`] says.
    pub(super) fn suit_the_layer_to_the_brush(
        &mut self,
        name: Option<&str>,
        metal: Option<Metal>,
    ) -> bool {
        let Some(blend) = self.blend_in_hand() else { return false };
        // A stroke on a Varnish layer lays its finish and not a colour
        // (`app/coats.rs`): a brush that covers leaves it be while the
        // varnish is in hand, and leaves it for a colour's layer when a
        // colour is (a colour chosen while erasing, then Paint).
        if blend == Blend::Normal
            && self.on_a_varnish_layer()
            && metal.is_none()
            && self.painting.varnish
        {
            return false;
        }
        self.suit_the_layer(name.unwrap_or(blend.label()), blend, metal)
    }

    /// The active layer suited to a varnish of the rack: a Varnish layer,
    /// as an empty one becomes and one with paint gets over it, named
    /// plainly "Varnish" since a later varnish taken up lays its own finish
    /// on it. Nothing when it is a Varnish layer already. True where it was
    /// refused.
    pub(super) fn suit_the_layer_for_a_varnish(&mut self) -> bool {
        self.suit_the_layer(Blend::Varnish.label(), Blend::Varnish, Some(Metal::No))
    }

    /// Whether a stroke now lays a varnish's finish and not the colour in
    /// hand: the active layer is a Varnish layer and the brush is not
    /// erasing. What the colour in hand shows ([`Hani::paint_in_hand`]).
    pub(super) fn lays_a_finish(&self) -> bool {
        // In the Decal touch a stamp is laid in the colour in hand, unless
        // the varnish is in hand (`app/decal.rs`).
        let decal = self.catch.kind == crate::app::PaintTouch::Decal;
        self.painting.mode != crate::app::PaintMode::Erase
            && self.on_a_varnish_layer()
            && (!decal || self.painting.varnish)
    }

    /// Whether the active layer is a Varnish layer.
    pub(super) fn on_a_varnish_layer(&self) -> bool {
        self.doc.active_volume().layers().active_blend() == Blend::Varnish
    }

    /// After a way of painting or a touch is chosen: a varnish in hand is
    /// left when the layer it went to is not a Varnish layer (a glaze, a
    /// wash's or a contrast's touch, each wanting a layer of its own and a
    /// colour), and kept while erasing, which asks no layer.
    pub(super) fn varnish_left_or_kept(&mut self) {
        if self.painting.mode != crate::app::PaintMode::Erase && !self.on_a_varnish_layer() {
            self.painting.varnish = false;
        }
    }

    /// A colour chosen by any road (its hex, its channels, a swatch, the
    /// eyedropper) is a colour to paint with: a brush on a Varnish layer
    /// leaves it for a layer the brush in hand suits, as taking up a paint
    /// of the rack does. Found in review of issue 240: after a varnish,
    /// the colour in hand showed a colour and strokes laid the varnish. So
    /// where that layer is refused the varnish stays in hand, and the colour
    /// is not taken.
    pub(super) fn take_up_colour(&mut self, colour: [u8; 3]) {
        let was = self.on_the_brush();
        self.painting.colour = colour;
        self.painting.metal = Metal::No;
        self.painting.varnish = false;
        if self.painting.mode == crate::app::PaintMode::Erase || !self.on_a_varnish_layer() {
            return;
        }
        if let Some(blend) = self.blend_in_hand()
            && self.suit_the_layer(blend.label(), blend, Some(Metal::No))
        {
            self.put_back_on_the_brush(was);
        }
    }

    /// Give the active layer `blend`, and `metal` where it is given: an
    /// empty unlocked layer takes them, and one with paint on it gets a new
    /// layer over it that has them, named `name`. One undo entry.
    ///
    /// So what LAYERS' *Metal* and *Chrome* set (issue 270, piece 4) is
    /// written over by a paint of the rack taken up while the chosen layer
    /// has no paint and is not locked, and its blend or metal is not the
    /// paint's; on a layer with paint the paint goes on a new layer over it,
    /// and the one set by hand is left as it was.
    ///
    /// True where it was refused, by the memory ceiling (`app/ceiling.rs`) or
    /// by a body that holds no more layers, so that what asked for it can put
    /// back what it set ([`Hani::put_back_on_the_brush`]); the status line has
    /// said why.
    fn suit_the_layer(&mut self, name: &str, blend: Blend, metal: Option<Metal>) -> bool {
        let body = self.doc.active();
        let volume = self.doc.active_volume();
        let layers = volume.layers();
        let meta = layers.metas()[layers.active()].clone();
        if meta.blend == blend && metal.is_none_or(|metal| metal == Metal::of(&meta)) {
            return false;
        }
        let keep_metal = metal.unwrap_or(Metal::of(&meta));
        let metal = metal.unwrap_or(Metal::No);
        let active = layers.active();
        let empty = volume.paint().is_empty();
        let (metas, active_id) = (layers.metas(), layers.active_id());
        let before = if empty && !meta.locked {
            Before::Settings(metas, active_id)
        } else {
            Before::Added(metas, active_id)
        };
        // See `app/ceiling.rs`.
        let (change, what) = if empty && !meta.locked {
            let metal = keep_metal != Metal::No;
            (
                PaintChange::Meta(active, LayerMeta { blend, metal, ..meta.clone() }),
                "the layer's setting",
            )
        } else {
            let metal = metal != Metal::No;
            let new = LayerMeta { blend, metal, ..LayerMeta::plain(0, name) };
            (PaintChange::Added { metas: vec![new], laid: Vec::new() }, "a new layer")
        };
        if self.no_room_to_paint(what, &change) {
            return true;
        }
        let volume = self.doc.active_volume_mut();
        let said = if empty && !meta.locked {
            volume.set_layer_meta(
                active,
                LayerMeta {
                    blend,
                    metal: keep_metal != Metal::No,
                    chrome: keep_metal == Metal::Chrome,
                    // It is the paint's now, and no longer a decal's.
                    decal: false,
                    ..meta.clone()
                },
            );
            format!("layer {} is now {}", meta.name, blend.label())
        } else if let Some(id) = volume.add_layer(name, blend) {
            if metal != Metal::No
                && let Some(at) = volume.layers().index_of(id)
            {
                let meta = volume.layers().metas()[at].clone();
                let chrome = metal == Metal::Chrome;
                volume.set_layer_meta(at, LayerMeta { metal: true, chrome, ..meta });
            }
            format!("new layer {name}, {}", blend.label())
        } else {
            self.status = Status::refused(format!(
                "a body holds {} layers at most",
                hani_core::paint::layers::MAX_LAYERS
            ));
            return true;
        };
        self.status = Status::told(said.clone());
        self.push_layers_entry(body, before, None, &said);
        self.remesh_dirty();
        false
    }

    /// Why the active layer refuses paint, being hidden or locked: nothing
    /// where it takes it.
    pub(super) fn why_no_paint(&self) -> Option<String> {
        let layers = self.doc.active_volume().layers();
        let metas = layers.metas();
        let meta = metas.get(layers.active())?;
        match (meta.locked, meta.visible) {
            (true, _) => Some(format!("{} is locked", meta.name)),
            (_, false) => Some(format!("{} is hidden", meta.name)),
            _ => None,
        }
    }

    /// Whether the active layer refuses paint; and if so the status line says
    /// why. Asked before a stroke, a fill or a coat in colour.
    pub(super) fn layer_refuses_paint(&mut self) -> bool {
        let why = self.why_no_paint();
        if let Some(why) = &why {
            self.status = Status::refused(why.as_str());
        }
        why.is_some()
    }

    /// LAYERS: which layer a stroke goes to is chosen here, as which body
    /// is in the bodies block. Its heading folds (issue 270).
    pub(super) fn layers_block(&self) -> super::folds::Panel<'_> {
        self.section(PanelSection::Layers, || self.layers_panel())
    }

    /// The LAYERS block: the stack top first, each with its eye and its
    /// lock, the active one's blend, opacity, metal and chrome, and what can
    /// be done to the stack.
    pub(super) fn layers_panel(&self) -> Element<'_, Message> {
        let volume = self.doc.active_volume();
        let layers = volume.layers();
        let metas = layers.metas();
        let active = layers.active();
        let len = metas.len();
        let send = |message: LayersMessage| Message::Layers(message);

        let mut list = column![].spacing(theme::S1);
        for (index, meta) in metas.iter().enumerate().rev() {
            let on = index == active;
            let eye = if meta.visible { icon::IconName::Eye } else { icon::IconName::EyeOff };
            let ink = if meta.visible { theme::TEXT } else { theme::TEXT_MUTE };
            let name: Element<'_, Message> = if on {
                text_input("Layer", &meta.name)
                    .on_input(move |typed| send(LayersMessage::Renamed(index, typed)))
                    .size(theme::LABEL_SIZE)
                    .padding(theme::PAD_FIELD)
                    .width(Length::Fill)
                    .into()
            } else {
                // Words and no button: the press is the row's, below. Padded
                // as the field the active row has here, so that a name does
                // not move when its row is chosen.
                iced::widget::container(text(meta.name.clone()).size(theme::LABEL_SIZE).color(ink))
                    .padding(theme::PAD_FIELD)
                    .width(Length::Fill)
                    .into()
            };
            let blend = crate::ui::tip(
                text(meta.blend.label()).size(theme::LABEL_SIZE).color(theme::TEXT_MUTE),
                super::tips::blend(meta.blend),
            );
            let line = row![
                crate::ui::icon_button(eye, "Show or hide")
                    .drawing(crate::ui::Drawing::Inline)
                    .fitted(theme::PAD_CHOICE)
                    .quiet()
                    .ink(ink)
                    .on_press(send(LayersMessage::Shown(index))),
                name,
                blend,
                crate::ui::tip(
                    crate::ui::toggle("Lock", meta.locked, send(LayersMessage::Locked(index)))
                        .width(Length::Shrink),
                    "Takes no paint",
                ),
            ]
            .spacing(theme::S2)
            .align_y(Alignment::Center);
            // The whole row chooses its layer, as a body's row chooses its
            // body (`Hani::body_row`): a press on the name, on the blend
            // beside it or on the room between them. Only the name took the
            // press before, a button drawn as a field, and a press anywhere
            // else on the row did nothing (issue 375, found by the maintainer
            // on 2026-12-12). The eye and the Lock are buttons, which capture
            // their press before the row's `mouse_area` sees it, so neither
            // changes which layer is painted on. The active row has the
            // area and no press, so that the rows are one shape of widget
            // whichever is chosen.
            let held = iced::widget::container(line).padding(2).width(Length::Fill).style(if on {
                theme::body_row_active
            } else {
                theme::body_row
            });
            let area = iced::widget::mouse_area(held);
            list = list.push(if on {
                area
            } else {
                area.interaction(iced::mouse::Interaction::Pointer)
                    .on_press(send(LayersMessage::Chosen(index)))
            });
        }

        let meta = &metas[active];
        let blends = meta.blends(self.doc.active_volume().layer_is_painted(active));
        let blend = row![
            text("Blend").size(theme::LABEL_SIZE).color(theme::TEXT_DIM),
            crate::ui::tip(
                pick_list(blends, Some(meta.blend), move |blend| {
                    send(LayersMessage::Blended(active, blend))
                })
                .text_size(theme::LABEL_SIZE)
                .width(Length::Fill),
                super::tips::blend(meta.blend),
            ),
        ]
        .spacing(theme::S2)
        .align_y(Alignment::Center);
        let opacity = crate::ui::number(
            &self.drafts,
            opacity_field(self.doc.active(), meta.id),
            "Layer opacity",
            meta.opacity,
            OPACITY_SPEC,
            move |opacity| send(LayersMessage::Opacity(active, opacity)),
        );

        // Each a share of the row by what it shows, so that the row fills
        // the dock and no label is squeezed.
        let icon_button = |name: icon::IconName,
                           tip: &'static str,
                           message: Option<Message>|
         -> Element<'static, Message> {
            let ink = if message.is_some() { theme::TEXT } else { theme::TEXT_MUTE };
            crate::ui::icon_button(name, tip)
                .drawing(crate::ui::Drawing::Inline)
                .share(2)
                .ink(ink)
                .on_press_maybe(message)
                .into()
        };
        let word = |label: &'static str, what: Option<&'static str>, message: Option<Message>| {
            let ink = if message.is_some() { theme::TEXT } else { theme::TEXT_MUTE };
            iced::widget::container(crate::ui::tip_maybe(
                button(
                    text(label)
                        .size(theme::LABEL_SIZE)
                        .color(ink)
                        .align_x(Alignment::Center)
                        .width(Length::Fill),
                )
                .width(Length::Fill)
                .padding(theme::PAD_CHOICE)
                .style(theme::tool_button)
                .on_press_maybe(message),
                what,
            ))
            .width(Length::FillPortion(label.len() as u16))
        };
        let full = len >= hani_core::paint::layers::MAX_LAYERS;
        let actions = row![
            icon_button(
                icon::IconName::Plus,
                "New layer",
                (!full).then(|| send(LayersMessage::Added))
            ),
            icon_button(
                icon::IconName::Copy,
                "Duplicate",
                (!full).then(|| send(LayersMessage::Duplicated(active)))
            ),
            word("Up", None, (active + 1 < len).then(|| send(LayersMessage::Raised(active)))),
            word("Down", None, (active > 0).then(|| send(LayersMessage::Lowered(active)))),
            icon_button(
                icon::IconName::MergeDown,
                "Merge down",
                (active > 0).then(|| send(LayersMessage::MergedDown(active))),
            ),
            word(
                "Flatten",
                Some("Into one, keeping metal and varnish on their own"),
                (len > 1).then(|| send(LayersMessage::Flattened))
            ),
            icon_button(
                icon::IconName::Trash,
                "Delete layer",
                Some(send(LayersMessage::Deleted(active)))
            ),
        ]
        .spacing(theme::S1)
        .align_y(Alignment::Center);

        // The chosen layer's metal (issue 270, piece 4). A paint of the
        // rack taken up may set them again: see `suit_the_layer`.
        let boxes = MetalBoxes::of(meta);
        let metal_greyed = (!boxes.metal_live).then_some(VARNISH_IS_ITS_FINISH);
        let metal = row![
            crate::ui::tip_unless(
                checkbox(boxes.metal)
                    .label("Metal")
                    .style(theme::tick)
                    .on_toggle_maybe(
                        boxes
                            .metal_live
                            .then_some(move |on| send(LayersMessage::Metal(active, on)))
                    )
                    .text_size(theme::LABEL_SIZE),
                "With flakes; a varnish layer's is its finish's",
                metal_greyed,
            ),
            crate::ui::tip_unless(
                checkbox(boxes.chrome)
                    .label("Chrome")
                    .style(theme::tick)
                    .on_toggle_maybe(
                        boxes
                            .chrome_live
                            .then_some(move |on| send(LayersMessage::Chrome(active, on)))
                    )
                    .text_size(theme::LABEL_SIZE),
                "A mirror, with no flakes: with Metal on",
                metal_greyed.or((!boxes.chrome_live).then_some(NO_METAL_TO_MIRROR)),
            ),
        ]
        .spacing(theme::S4)
        .align_y(Alignment::Center);

        // Pooling and Sparkle are FILM's, beside this (`app/pooling.rs`).
        column![list, actions, blend, opacity, metal].spacing(theme::S2).into()
    }
}

/// What LAYERS's *Metal* and *Chrome* show for a layer, and whether each
/// can be pressed. A Varnish layer takes no metal, its finish being its
/// strokes', so both are unticked and greyed on one whatever its flags,
/// which are kept: the layer given another blend is metal again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct MetalBoxes {
    pub metal: bool,
    pub chrome: bool,
    pub metal_live: bool,
    pub chrome_live: bool,
}

impl MetalBoxes {
    pub(super) fn of(meta: &LayerMeta) -> Self {
        let takes = meta.blend != Blend::Varnish;
        Self {
            metal: takes && meta.metal,
            chrome: takes && meta.metal && meta.chrome,
            metal_live: takes,
            chrome_live: takes && meta.metal,
        }
    }
}

/// The field a layer's opacity is typed in. The layers of each body are
/// numbered from one, so a layer is told by its body too.
pub(super) fn opacity_field(body: NodeId, layer: LayerId) -> Field {
    Field::of("layer.opacity", u64::from(body.0) << 32 | u64::from(layer))
}

/// The layer a message sets, and what it is once set: the one place that
/// says what a setting does. The layer as it was where the message changes
/// nothing: a blend chosen again, which the menu sends, and a metal box
/// pressed where it is greyed. `None` for a message that sets no layer, or
/// one that is not there.
fn set_by(message: &LayersMessage, metas: &[LayerMeta]) -> Option<(usize, LayerMeta)> {
    let at = match *message {
        LayersMessage::Shown(at)
        | LayersMessage::Locked(at)
        | LayersMessage::Blended(at, _)
        | LayersMessage::Opacity(at, _)
        | LayersMessage::Metal(at, _)
        | LayersMessage::Chrome(at, _)
        | LayersMessage::Renamed(at, _) => at,
        LayersMessage::Added
        | LayersMessage::Chosen(_)
        | LayersMessage::Raised(_)
        | LayersMessage::Lowered(_)
        | LayersMessage::Duplicated(_)
        | LayersMessage::MergedDown(_)
        | LayersMessage::Deleted(_)
        | LayersMessage::Flattened => return None,
    };
    let mut meta = metas.get(at)?.clone();
    // A Varnish layer's finish is its strokes', which a flag does not
    // change, so both boxes are refused there as greyed.
    let boxes = MetalBoxes::of(&meta);
    match message {
        LayersMessage::Shown(_) => meta.visible = !meta.visible,
        LayersMessage::Locked(_) => meta.locked = !meta.locked,
        LayersMessage::Blended(_, blend) => meta.blend = *blend,
        LayersMessage::Opacity(_, opacity) => meta.opacity = OPACITY_SPEC.held(*opacity),
        LayersMessage::Metal(_, on) if boxes.metal_live => {
            // Chrome is nothing without metal, and a file keeps none
            // without it (`hani_core::paint::layer_file`).
            (meta.metal, meta.chrome) = (*on, *on && meta.chrome);
        }
        LayersMessage::Chrome(_, on) if boxes.chrome_live => meta.chrome = *on,
        LayersMessage::Renamed(_, name) => meta.name.clone_from(name),
        _ => {}
    }
    // A decal's layer says in its name what its metal is.
    if Metal::of(&meta) != Metal::of(&metas[at])
        && let Some(name) = super::decal_slots::renamed_for_its_metal(&meta)
    {
        meta.name = name;
    }
    Some((at, meta))
}

/// What a message of the layers would do to the paint's charge, as
/// [`hani_core::paint::growth::PaintChange`], with the words for its
/// refusal: a layer added or copied, and a setting that can make the stack
/// compose more (a blend, metal, shown, opacity), `set` being what
/// [`set_by`] says it makes. `None` for a message that cannot add to the
/// document.
fn layer_growth(
    message: &LayersMessage,
    set: Option<&(usize, LayerMeta)>,
) -> Option<(&'static str, PaintChange)> {
    match *message {
        LayersMessage::Added => Some((
            "a new layer",
            PaintChange::Added { metas: vec![LayerMeta::plain(0, "")], laid: Vec::new() },
        )),
        LayersMessage::Duplicated(index) => {
            Some(("a copy of the layer", PaintChange::Duplicated(index)))
        }
        LayersMessage::Shown(_)
        | LayersMessage::Blended(..)
        | LayersMessage::Opacity(..)
        | LayersMessage::Metal(..) => {
            let (index, meta) = set?.clone();
            Some(("the layer's setting", PaintChange::Meta(index, meta)))
        }
        _ => None,
    }
}

/// The layers done the way a user does them: messages in, the body's
/// stack and the history looked at afterwards.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{BrushMessage, PaintTouchMessage, PaintingMessage, WorkspaceMessage};
    use glam::IVec3;
    use hani_core::paint::field::BARE;
    use hani_core::{BrushKind, PROTECTED};

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    fn layers(app: &mut Hani, message: LayersMessage) {
        update(app, Message::Layers(message));
    }

    fn app() -> Hani {
        set_up(Hani::with_tablet(crate::tablet::Tablet::inert()))
    }

    /// The readout's count of undo steps is the history's after a change to
    /// the layers, and after its undo (issue 655): it was one short, the
    /// number kept beside the history not having been told of the entry.
    #[test]
    fn the_readout_counts_a_change_to_the_layers() {
        let mut app = app();
        assert!(
            app.history_line().starts_with("history 0 undo / 0 redo"),
            "{}",
            app.history_line()
        );
        layers(&mut app, LayersMessage::Added);
        assert!(
            app.history_line().starts_with("history 1 undo / 0 redo"),
            "{}",
            app.history_line()
        );
        update(&mut app, Message::Undo);
        assert!(
            app.history_line().starts_with("history 0 undo / 1 redo"),
            "{}",
            app.history_line()
        );
    }

    /// The same over a 10 mm ball, for a test that coats the whole body or
    /// asks what holds whatever its size
    /// ([`with_ball`](crate::app::test_support::with_ball)).
    fn app_on_a_small_ball() -> Hani {
        set_up(crate::app::test_support::with_ball(10.0))
    }

    fn set_up(mut app: Hani) -> Hani {
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
        app
    }

    fn names(app: &Hani) -> Vec<String> {
        app.doc.active_volume().layers().metas().into_iter().map(|meta| meta.name).collect()
    }

    /// Some voxel of the surface with paint on a layer.
    fn painted_cell(app: &Hani) -> IVec3 {
        let volume = app.doc.active_volume();
        let cells = volume.layer_fields().into_iter().find_map(|field| {
            hani_core::testing::painted_cells(volume, field).first().map(|(cell, _)| *cell)
        });
        cells.expect("nothing is painted")
    }

    fn at(app: &Hani, cell: IVec3) -> Vec<[u8; 4]> {
        app.doc.active_volume().layer_fields().iter().map(|field| field.at(cell)).collect()
    }

    /// A coat goes on the active layer; a new layer over it takes the next
    /// coat and leaves the first; undo takes them off in turn.
    #[test]
    fn a_coat_goes_on_the_active_layer_and_each_undoes() {
        let mut app = app();
        update(&mut app, Message::Painting(crate::app::PaintingMessage::Colour([200, 0, 0])));
        update(&mut app, Message::Painting(crate::app::PaintingMessage::Coated));
        let cell = painted_cell(&app);
        let red = at(&app, cell)[0];

        layers(&mut app, LayersMessage::Added);
        assert_eq!(names(&app), ["Paint", "Layer 2"]);
        update(&mut app, Message::Painting(crate::app::PaintingMessage::Colour([0, 0, 200])));
        update(&mut app, Message::Painting(crate::app::PaintingMessage::Coated));
        let both = at(&app, cell);
        assert_eq!(both[0], red, "the coat on the new layer reached the one under it");
        assert_ne!(both[1], BARE);

        update(&mut app, Message::Undo);
        assert_eq!(at(&app, cell), vec![red, BARE]);
        update(&mut app, Message::Undo);
        assert_eq!(names(&app), ["Paint"], "undo did not take the layer off");
        update(&mut app, Message::Redo);
        update(&mut app, Message::Redo);
        assert_eq!(at(&app, cell), both);
    }

    /// A locked or hidden layer takes no paint, and the status says why.
    #[test]
    fn a_locked_or_hidden_layer_takes_no_paint() {
        for message in [LayersMessage::Locked(0), LayersMessage::Shown(0)] {
            let mut app = app();
            layers(&mut app, message);
            update(&mut app, Message::Painting(crate::app::PaintingMessage::Coated));
            assert!(app.doc.active_volume().paint().is_empty(), "a refused layer took paint");
            assert!(app.status.starts_with("Paint is"), "the status said {}", app.status);
        }
    }

    /// A drag of the opacity, however many steps, is one undo entry, and so
    /// is a name typed; a second drag after anything else is another.
    #[test]
    fn a_drag_of_the_opacity_is_one_undo() {
        let mut app = app();
        layers(&mut app, LayersMessage::Added);
        let revision = app.history.revision();
        for step in 1..=10 {
            layers(&mut app, LayersMessage::Opacity(1, 1.0 - step as f32 * 0.05));
        }
        for typed in ["S", "Sh", "Sha", "Shade"] {
            layers(&mut app, LayersMessage::Renamed(1, typed.to_string()));
        }
        assert_eq!(app.history.revision(), revision + 2, "the drag and the name were not one each");
        let meta = &app.doc.active_volume().layers().metas()[1];
        assert_eq!(meta.name, "Shade");
        assert!((meta.opacity - 0.5).abs() < 1e-6);
        update(&mut app, Message::Undo);
        assert_eq!(names(&app), ["Paint", "Layer 2"]);
        update(&mut app, Message::Undo);
        assert!((app.doc.active_volume().layers().metas()[1].opacity - 1.0).abs() < 1e-6);
    }

    /// The stack's order, a merge and a flatten, by their buttons.
    #[test]
    fn the_stack_moves_merges_and_flattens() {
        let mut app = app();
        layers(&mut app, LayersMessage::Added);
        layers(&mut app, LayersMessage::Added);
        assert_eq!(names(&app), ["Paint", "Layer 2", "Layer 3"]);
        layers(&mut app, LayersMessage::Lowered(2));
        assert_eq!(names(&app), ["Paint", "Layer 3", "Layer 2"]);
        assert_eq!(app.doc.active_volume().layers().active(), 1, "the moved layer is not active");
        layers(&mut app, LayersMessage::MergedDown(1));
        assert_eq!(names(&app), ["Paint", "Layer 2"]);
        layers(&mut app, LayersMessage::Flattened);
        assert_eq!(names(&app), ["Paint"]);
        assert!(app.doc.active_volume().layers().is_plain());
        // The flatten, the merge and the move.
        for _ in 0..3 {
            update(&mut app, Message::Undo);
        }
        assert_eq!(names(&app), ["Paint", "Layer 2", "Layer 3"]);
    }

    /// A merge and a flatten asked for the moment the unpainted colour
    /// changed keep the paint as it is seen over the new colour: the films
    /// waited for the colour to be still, and were kept over the old one.
    #[test]
    fn a_merge_at_once_after_a_change_of_the_bare_colour_is_over_the_new_one() {
        use crate::app::lighting::{LightingMessage, Tint, Unpainted};
        let kept = |wait: bool, merge: LayersMessage| {
            // Folders of its own: the colour is kept, and read at a start.
            let mut app = set_up(crate::app::test_support::app_of_its_own_over(4.0));
            layers(&mut app, LayersMessage::Added);
            layers(&mut app, LayersMessage::Blended(1, Blend::Glaze));
            update(&mut app, Message::Painting(crate::app::PaintingMessage::Coated));
            update(&mut app, Message::Lighting(LightingMessage::Material(Unpainted::Resin)));
            let colour = LightingMessage::Colour(Tint::Resin, [40, 90, 200]);
            update(&mut app, Message::Lighting(colour));
            if wait {
                app.keep_lighting();
                update(&mut app, Message::Frame);
            }
            layers(&mut app, merge);
            let volume = app.doc.active_volume();
            hani_core::testing::painted_cells(volume, volume.display_paint())
        };
        for merge in [LayersMessage::MergedDown(1), LayersMessage::Flattened] {
            let settled = kept(true, merge.clone());
            assert!(!settled.is_empty());
            assert!(kept(false, merge.clone()) == settled, "{merge:?} is over the old colour");
        }
    }

    /// A mask still holds paint back on a layer.
    #[test]
    fn a_mask_holds_paint_off_a_layer() {
        let mut app = app();
        layers(&mut app, LayersMessage::Added);
        let volume = app.doc.active_volume_mut();
        let (low, high) = volume.world_bounds().expect("a body");
        let (lo, hi) = volume.voxel_bounds(low, high);
        volume.edit_mask(lo, hi, |_, _, _| PROTECTED);
        update(&mut app, Message::Painting(crate::app::PaintingMessage::Coated));
        assert!(app.doc.active_volume().paint().is_empty(), "paint went under the mask");
    }

    /// The block draws with one layer and with many.
    #[test]
    fn the_block_draws() {
        let mut app = app();
        drop(app.layers_block());
        layers(&mut app, LayersMessage::Added);
        layers(&mut app, LayersMessage::Duplicated(1));
        assert_eq!(names(&app), ["Paint", "Layer 2", "Layer 2 copy"]);
        assert_eq!(app.doc.active_volume().layers().active(), 2);
        drop(app.layers_block());
    }

    /// A layer's row pressed anywhere that is not its eye or its Lock makes
    /// it the active layer: on its name, on its blend beside the name, and
    /// on the room between the two. Only the name took a press before, a
    /// button drawn as a field, and the rest of the row did nothing (issue
    /// 375, found by the maintainer on 2026-12-12). The Lock goes on locking and
    /// chooses nothing. Pressed on the dock as drawn, and once through the
    /// whole window, a pass of iced's loop for the move, the press and the
    /// release, as the running application gets them.
    #[test]
    fn a_row_pressed_anywhere_is_the_active_layer() {
        use super::super::pressing::{Screen, press_in_passes, stands_down};
        if stands_down("a layer's row") {
            return;
        }
        let mut app = app();
        app.page = None;
        update(
            &mut app,
            Message::Workspace(WorkspaceMessage::Chosen(crate::app::Workspace::Paint)),
        );
        update(
            &mut app,
            Message::Workspace(WorkspaceMessage::TabChosen(crate::app::DockTab::Model)),
        );
        layers(&mut app, LayersMessage::Added);
        layers(&mut app, LayersMessage::Blended(1, Blend::Wash));
        layers(&mut app, LayersMessage::Added);
        assert_eq!(names(&app), ["Paint", "Layer 2", "Layer 3"]);
        let active = |app: &Hani| app.doc.active_volume().layers().active();
        let top = |app: &mut Hani| {
            layers(app, LayersMessage::Chosen(2));
            assert_eq!(active(app), 2);
        };
        assert_eq!(active(&app), 2);

        // On the name.
        let said = Screen::of(app.dock()).press("Layer 2");
        assert!(matches!(said[..], [Message::Layers(LayersMessage::Chosen(1))]), "{said:?}");
        for message in said {
            update(&mut app, message);
        }
        assert_eq!(active(&app), 1, "a press on the name chose no layer");

        // On the blend, which only this row says.
        top(&mut app);
        let said = Screen::of(app.dock()).press("Wash");
        assert!(matches!(said[..], [Message::Layers(LayersMessage::Chosen(1))]), "{said:?}");

        // On the room between the name and the blend.
        let (said, locked) = {
            let mut screen = Screen::of(app.dock());
            let words = screen.words();
            let place = |wanted: &str| {
                let found: Vec<_> = words.iter().filter(|(word, _)| word == wanted).collect();
                assert_eq!(found.len(), 1, "{wanted:?} is drawn {} times", found.len());
                found[0].1
            };
            let wash = place("Wash");
            let between = iced::Point::new(wash.x - 2.0, wash.center().y);
            assert!(!place("Layer 2").contains(between), "that is on the name");
            // The Lock of that row: the nearest of the three to its line.
            let lock = words
                .iter()
                .filter(|(word, _)| word == "Lock")
                .map(|(_, bounds)| bounds.center())
                .min_by(|a, b| (a.y - between.y).abs().total_cmp(&(b.y - between.y).abs()))
                .expect("a Lock is drawn");
            (screen.press_at(between), screen.press_at(lock))
        };
        assert!(matches!(said[..], [Message::Layers(LayersMessage::Chosen(1))]), "{said:?}");
        assert!(matches!(locked[..], [Message::Layers(LayersMessage::Locked(1))]), "{locked:?}");

        // Through the whole window, the row above and the row under.
        for (label, wanted) in [("Wash", 1), ("Layer 3", 2), ("Layer 2", 1)] {
            let said = press_in_passes(
                &mut app,
                |app| app.view(),
                update,
                iced::Size::new(1400.0, 900.0),
                label,
            );
            assert_eq!(active(&app), wanted, "a press on {label} chose no layer: {said:?}");
        }
    }

    fn meta(app: &Hani, at: usize) -> LayerMeta {
        app.doc.active_volume().layers().metas()[at].clone()
    }

    /// Whether `layer`'s metal and chrome are set.
    fn finish(app: &Hani, at: usize) -> (bool, bool) {
        let meta = meta(app, at);
        (meta.metal, meta.chrome)
    }

    /// The chosen layer's metal and chrome, by their controls (issue 270,
    /// piece 4): each one undo entry, and what is painted turns metal and
    /// back with it; chrome wants metal, and metal off takes chrome with
    /// it; a locked layer is not refused, as its blend and its opacity are
    /// not; a Varnish layer, whose finish is its strokes', is; and the
    /// layer set is the one the message names, whichever is active.
    #[test]
    fn metal_and_chrome_are_set_by_hand_and_undo() {
        let mut app = app();
        update(&mut app, Message::Painting(crate::app::PaintingMessage::Coated));
        let cell = painted_cell(&app);
        let metal_at = |app: &Hani| app.doc.active_volume().finish_at(cell).metal;
        assert!(metal_at(&app) < 0.05, "the coat is metal before any is asked");
        let revision = app.history.revision();

        layers(&mut app, LayersMessage::Chrome(0, true));
        assert_eq!(finish(&app, 0), (false, false), "chrome went on without metal");
        assert_eq!(app.history.revision(), revision, "a refused chrome was an undo entry");
        layers(&mut app, LayersMessage::Metal(0, true));
        assert!(metal_at(&app) > 0.9, "the coat on a metal layer is not metal");
        layers(&mut app, LayersMessage::Chrome(0, true));
        assert_eq!(finish(&app, 0), (true, true));
        layers(&mut app, LayersMessage::Metal(0, false));
        assert_eq!(finish(&app, 0), (false, false), "metal off left chrome on");
        assert!(metal_at(&app) < 0.05, "metal off left the coat metal");
        assert_eq!(app.history.revision(), revision + 3, "not one entry each");

        update(&mut app, Message::Undo);
        assert_eq!(finish(&app, 0), (true, true));
        assert!(metal_at(&app) > 0.9, "the undo did not put the metal back on the coat");
        update(&mut app, Message::Undo);
        assert_eq!(finish(&app, 0), (true, false));
        update(&mut app, Message::Undo);
        assert_eq!(finish(&app, 0), (false, false));
        for _ in 0..3 {
            update(&mut app, Message::Redo);
        }
        assert_eq!(finish(&app, 0), (false, false));

        // Locked: set all the same.
        layers(&mut app, LayersMessage::Locked(0));
        layers(&mut app, LayersMessage::Metal(0, true));
        assert_eq!(finish(&app, 0), (true, false), "a locked layer's metal was refused");

        // The layer named, not the one active.
        layers(&mut app, LayersMessage::Added);
        assert_eq!(app.doc.active_volume().layers().active(), 1);
        layers(&mut app, LayersMessage::Metal(0, false));
        assert_eq!(finish(&app, 0), (false, false));
        assert_eq!(finish(&app, 1), (false, false), "the active layer was set");
        assert_eq!(app.doc.active_volume().layers().active(), 1, "the active layer moved");

        // A Varnish layer: refused, and no undo entry.
        layers(&mut app, LayersMessage::Blended(1, Blend::Varnish));
        let revision = app.history.revision();
        layers(&mut app, LayersMessage::Metal(1, true));
        assert_eq!(finish(&app, 1), (false, false), "a Varnish layer was made metal");
        assert_eq!(app.history.revision(), revision);
        drop(app.layers_block());
    }

    /// Metal and chrome set by hand on a layer that is not the first come
    /// back from a saved file.
    #[test]
    fn metal_and_chrome_set_by_hand_are_kept_in_the_file() {
        let directory = hani_core::testing::Scratch::new("layer-metal");
        let path = directory.join("metal.hani");
        let mut app = app();
        layers(&mut app, LayersMessage::Added);
        update(&mut app, Message::Painting(crate::app::PaintingMessage::Coated));
        layers(&mut app, LayersMessage::Metal(1, true));
        layers(&mut app, LayersMessage::Chrome(1, true));
        app.save_project(&path);
        assert!(app.status.starts_with("saved"), "save reported: {}", app.status);

        let mut reopened = Hani::with_tablet(crate::tablet::Tablet::inert());
        reopened.open_project(&path);
        assert!(reopened.status.starts_with("opened"), "open reported: {}", reopened.status);
        assert_eq!(names(&reopened), ["Paint", "Layer 2"]);
        assert_eq!(finish(&reopened, 0), (false, false));
        assert_eq!(finish(&reopened, 1), (true, true), "the layer's metal was not kept");
    }

    /// A paint of the rack taken up after metal is set by hand: on an empty
    /// layer it writes its own metal (none, for a plain paint) over the
    /// hand's; on a layer with paint it makes a layer of its own over it and
    /// leaves the hand's be; and a touch chosen keeps the hand's.
    #[test]
    fn a_paint_taken_up_after_metal_is_set_by_hand() {
        let plain = crate::paint_index::index()
            .iter()
            .position(|paint| paint.kind == crate::paint_index::Kind::Paint)
            .expect("a plain paint in the index");
        let take_up = |app: &mut Hani| {
            update(app, Message::Rack(crate::app::RackMessage::Tried(plain)));
        };

        let mut app = self::app();
        layers(&mut app, LayersMessage::Metal(0, true));
        layers(&mut app, LayersMessage::Chrome(0, true));
        take_up(&mut app);
        assert_eq!(names(&app), ["Paint"], "an empty layer was not suited in place");
        assert_eq!(finish(&app, 0), (false, false), "the plain paint left the hand's metal");
        update(&mut app, Message::Undo);
        assert_eq!(finish(&app, 0), (true, true), "the undo did not give the hand's metal back");

        let mut app = self::app();
        update(&mut app, Message::Painting(crate::app::PaintingMessage::Coated));
        layers(&mut app, LayersMessage::Metal(0, true));
        take_up(&mut app);
        assert_eq!(names(&app).len(), 2, "no layer of its own over the painted one");
        assert_eq!(finish(&app, 0), (true, false), "the painted layer's metal was written over");
        assert_eq!(finish(&app, 1), (false, false));

        let mut app = self::app();
        layers(&mut app, LayersMessage::Metal(0, true));
        update(
            &mut app,
            Message::PaintTouch(PaintTouchMessage::Chosen(crate::app::PaintTouch::Wash)),
        );
        assert_eq!(meta(&app, 0).blend, Blend::Wash, "the wash's touch did not suit the layer");
        assert_eq!(finish(&app, 0), (true, false), "a touch chosen took the hand's metal");
    }

    /// Every change to the layers that the file keeps marks the document
    /// changed, so that it asks before it is closed; the layer chosen does
    /// not, being where the brush goes and no edit (the review of pull
    /// request 354; none of these did before, on `main` too).
    #[test]
    fn a_change_to_the_layers_marks_the_document() {
        for (what, first, message) in every_change() {
            let mut app = coated_with_an_empty_layer_over();
            for message in first {
                update(&mut app, message);
            }
            app.unsaved = false;
            let revision = app.history.revision();
            update(&mut app, message);
            assert_ne!(app.history.revision(), revision, "{what} changed nothing");
            assert!(app.unsaved, "{what} did not mark the document changed");
        }
        let mut app = coated_with_an_empty_layer_over();
        app.unsaved = false;
        layers(&mut app, LayersMessage::Chosen(0));
        assert_eq!(app.doc.active_volume().layers().active(), 0);
        assert!(!app.unsaved, "the layer chosen marked the document changed");
    }

    /// Any of them that lets a deleted body go from the history says so, and
    /// not its own line over it (the review of pull request 827: a layer
    /// deleted said "deleted the layer").
    #[test]
    fn a_change_to_the_layers_says_a_deleted_body_went() {
        for (what, first, message) in every_change() {
            let mut app = coated_with_an_empty_layer_over();
            for message in first {
                update(&mut app, message);
            }
            crate::app::test_support::with_a_deleted_body_next_to_go(&mut app);
            update(&mut app, message);
            assert_eq!(app.history.stats().dropped_bodies, 1, "{what} let no body go");
            assert!(app.status.contains("deleted body"), "{what}: {}", app.status);
        }
    }

    /// A coat on the first layer, an empty one over it, chosen.
    fn coated_with_an_empty_layer_over() -> Hani {
        let mut app = app_on_a_small_ball();
        update(&mut app, Message::Painting(crate::app::PaintingMessage::Coated));
        layers(&mut app, LayersMessage::Added);
        app
    }

    /// Every change to the layers that the file keeps, on
    /// [`coated_with_an_empty_layer_over`]: its name, what comes first, and
    /// its message.
    fn every_change() -> Vec<(&'static str, Vec<Message>, Message)> {
        let wash = crate::paint_index::index()
            .iter()
            .position(|paint| paint.kind == crate::paint_index::Kind::Wash)
            .expect("a wash in the index");
        vec![
            ("a blend", vec![], Message::Layers(LayersMessage::Blended(1, Blend::Multiply))),
            ("an opacity", vec![], Message::Layers(LayersMessage::Opacity(1, 0.5))),
            ("a name", vec![], Message::Layers(LayersMessage::Renamed(1, "Shade".into()))),
            ("the eye", vec![], Message::Layers(LayersMessage::Shown(1))),
            ("the lock", vec![], Message::Layers(LayersMessage::Locked(1))),
            ("metal", vec![], Message::Layers(LayersMessage::Metal(1, true))),
            (
                "chrome",
                vec![Message::Layers(LayersMessage::Metal(1, true))],
                Message::Layers(LayersMessage::Chrome(1, true)),
            ),
            ("a layer added", vec![], Message::Layers(LayersMessage::Added)),
            ("a layer duplicated", vec![], Message::Layers(LayersMessage::Duplicated(1))),
            ("a layer raised", vec![], Message::Layers(LayersMessage::Raised(0))),
            ("a layer lowered", vec![], Message::Layers(LayersMessage::Lowered(1))),
            ("a merge down", vec![], Message::Layers(LayersMessage::MergedDown(1))),
            ("a layer deleted", vec![], Message::Layers(LayersMessage::Deleted(1))),
            ("a flatten", vec![], Message::Layers(LayersMessage::Flattened)),
            (
                "the layer a wash taken up makes",
                vec![Message::Layers(LayersMessage::Chosen(0))],
                Message::Rack(crate::app::RackMessage::Tried(wash)),
            ),
            ("a coat", vec![], Message::Coats(crate::app::CoatsMessage::BaseCoat)),
        ]
    }

    /// On a Varnish layer, which takes no metal, *Metal* and *Chrome* are
    /// drawn unticked and greyed, whatever its flags, which are kept for
    /// the blend it may be given again (the review of pull request 354:
    /// a metal layer made Varnish showed two ticks that could not be
    /// cleared). Elsewhere they show the flags, Chrome pressable with Metal.
    #[test]
    fn a_varnish_layer_shows_no_metal() {
        let metal = LayerMeta { metal: true, chrome: true, ..meta(&self::app(), 0) };
        assert_eq!(
            MetalBoxes::of(&LayerMeta { blend: Blend::Varnish, ..metal.clone() }),
            MetalBoxes { metal: false, chrome: false, metal_live: false, chrome_live: false }
        );
        assert_eq!(
            MetalBoxes::of(&metal),
            MetalBoxes { metal: true, chrome: true, metal_live: true, chrome_live: true }
        );
        assert_eq!(
            MetalBoxes::of(&LayerMeta { metal: false, chrome: false, ..metal.clone() }),
            MetalBoxes { metal: false, chrome: false, metal_live: true, chrome_live: false }
        );

        // By messages: a metal layer made Varnish keeps its flags under the
        // boxes, and is metal again when it is made Normal.
        let mut app = self::app();
        layers(&mut app, LayersMessage::Metal(0, true));
        layers(&mut app, LayersMessage::Blended(0, Blend::Varnish));
        let boxes = MetalBoxes::of(&meta(&app, 0));
        assert!(!boxes.metal && !boxes.metal_live, "a Varnish layer shows metal: {boxes:?}");
        layers(&mut app, LayersMessage::Blended(0, Blend::Normal));
        assert_eq!(finish(&app, 0), (true, false), "the metal was lost under the varnish");
    }

    /// The boxes as LAYERS draws them, pressed: *Metal* sends its message
    /// and *Chrome* only with it, and on a Varnish layer neither sends one
    /// (issue 355: only what the row asks was tested, not the row).
    #[test]
    fn the_metal_boxes_drawn_are_the_ones_said() {
        use super::super::pressing::{Screen, stands_down};
        if stands_down("LAYERS' Metal and Chrome") {
            return;
        }
        let mut app = self::app();
        let press = |app: &Hani, label: &str| Screen::of(app.layers_panel()).press(label);
        let metal = press(&app, "Metal");
        assert!(matches!(metal[..], [Message::Layers(LayersMessage::Metal(0, true))]), "{metal:?}");
        assert!(press(&app, "Chrome").is_empty(), "Chrome is live without Metal");
        layers(&mut app, LayersMessage::Metal(0, true));
        layers(&mut app, LayersMessage::Chrome(0, true));
        let metal = press(&app, "Metal");
        assert!(
            matches!(metal[..], [Message::Layers(LayersMessage::Metal(0, false))]),
            "Metal is not drawn ticked: {metal:?}"
        );
        let chrome = press(&app, "Chrome");
        assert!(
            matches!(chrome[..], [Message::Layers(LayersMessage::Chrome(0, false))]),
            "Chrome is not drawn ticked: {chrome:?}"
        );
        layers(&mut app, LayersMessage::Blended(0, Blend::Varnish));
        for label in ["Metal", "Chrome"] {
            let said = press(&app, label);
            assert!(said.is_empty(), "{label} is live on a Varnish layer: {said:?}");
        }
    }

    /// A layer with paint on it is not made a Varnish, nor one with a finish
    /// on it a layer of colour: the menu does not offer it, and it is refused
    /// if it is asked. A bare layer is made either.
    #[test]
    fn a_painted_layer_goes_on_holding_what_it_does() {
        let mut app = self::app();
        let blend = |app: &Hani| meta(app, 0).blend;
        let offered = |app: &Hani| {
            let volume = app.doc.active_volume();
            meta(app, 0).blends(volume.layer_is_painted(0))
        };
        assert_eq!(offered(&app), Blend::ALL);
        update(&mut app, Message::Painting(PaintingMessage::Coated));
        assert!(!offered(&app).contains(&Blend::Varnish));
        let revision = app.history.revision();
        layers(&mut app, LayersMessage::Blended(0, Blend::Varnish));
        assert_eq!((blend(&app), app.history.revision()), (Blend::Normal, revision));
        assert!(app.status.contains("cannot be made a Varnish"), "{}", app.status);
        layers(&mut app, LayersMessage::Blended(0, Blend::Wash));
        assert_eq!(blend(&app), Blend::Wash, "one blend of colour for another");

        let mut app = self::app();
        layers(&mut app, LayersMessage::Blended(0, Blend::Varnish));
        update(&mut app, Message::Painting(PaintingMessage::Coated));
        assert_eq!(offered(&app), [Blend::Varnish]);
        layers(&mut app, LayersMessage::Blended(0, Blend::Normal));
        assert_eq!(blend(&app), Blend::Varnish);
        assert!(app.status.contains("stays one"), "{}", app.status);
    }

    /// A setting set to what it is already writes no undo entry and leaves
    /// the document unchanged: the menu of blends sends the one it shows when
    /// it is pressed again (issue 355).
    #[test]
    fn a_setting_set_to_what_it_is_changes_nothing() {
        let mut app = self::app();
        layers(&mut app, LayersMessage::Blended(0, Blend::Wash));
        layers(&mut app, LayersMessage::Opacity(0, 1.0));
        layers(&mut app, LayersMessage::Metal(0, true));
        let is = meta(&app, 0);
        app.unsaved = false;
        let revision = app.history.revision();
        for same in [
            LayersMessage::Blended(0, Blend::Wash),
            LayersMessage::Opacity(0, 1.0),
            LayersMessage::Opacity(0, 7.0),
            LayersMessage::Metal(0, true),
            LayersMessage::Chrome(0, false),
            LayersMessage::Renamed(0, is.name.clone()),
            LayersMessage::Shown(9),
        ] {
            layers(&mut app, same.clone());
            assert_eq!(app.history.revision(), revision, "{same:?} wrote an entry");
            assert!(!app.unsaved, "{same:?} marked the document");
        }
        assert_eq!(meta(&app, 0), is);
        layers(&mut app, LayersMessage::Opacity(0, 0.5));
        assert!(app.unsaved && app.history.revision() != revision, "a change was not kept");
    }

    /// Metal and Chrome, greyed, say which of the two reasons it is: Chrome
    /// for want of Metal, and both on a Varnish layer.
    #[test]
    fn greyed_metal_and_chrome_say_why() {
        let mut app = app();
        let said = |app: &Hani| {
            let greyed = crate::ui::greyed_tips_drawn_by(|| app.layers_panel());
            let of = |start: &str| greyed.iter().find(|one| one.name.starts_with(start));
            ["With flakes", "A mirror"].map(|start| of(start).map(|one| one.why))
        };
        assert_eq!(said(&app), [None, Some(NO_METAL_TO_MIRROR)]);
        layers(&mut app, LayersMessage::Metal(0, true));
        assert_eq!(said(&app), [None, None]);
        layers(&mut app, LayersMessage::Blended(0, Blend::Varnish));
        assert_eq!(said(&app), [Some(VARNISH_IS_ITS_FINISH); 2]);
    }
}
