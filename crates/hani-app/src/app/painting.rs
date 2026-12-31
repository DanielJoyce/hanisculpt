// SPDX-License-Identifier: AGPL-3.0-only

//! The paint brush, painting: a colour under the brush, an opacity, and a
//! way of laying it.
//!
//! [`hani_core::paint::stroke`] is the brush. This is what the panel
//! offers of it and what a drag of the pointer does with it.
//!
//! # What a drag does
//!
//! A press starts a stroke, and the stroke lays one coat however many times
//! it crosses itself. Ctrl or alt takes paint off, by the brush's own
//! opacity and with its own soft edge. With
//! the eyedropper armed, a press takes the colour under the pointer and
//! nothing is painted until the next press.

use crate::ui::Spec;
use glam::Vec3;
use hani_core::paint::stroke::{Mode, PaintStroke, Pigment};
use hani_core::{BrushDirection, PastCeiling, Stamp};
use iced::widget::{button, checkbox, column, row, text};
use iced::{Alignment, Element, Length};

use super::Hani;
use super::status::Status;
use super::takes::Greyable;
use crate::app::ViewMessage;
use crate::message::Message;
use crate::theme;

/// How little and how much of itself a full touch of the brush may lay.
pub(super) const OPACITY_SPEC: Spec = Spec::share(0.05..=1.0);

/// How unlike the paint it began on a fill runs over, until it is told
/// otherwise: an eighth of the way from black to white. Enough to take a
/// shaded panel as one panel, and not enough to run from one colour onto
/// another.
const USUAL_LIKENESS: u8 = 32;

/// The colour the brush starts with: a red a miniature painter would know,
/// and not a grey that could be taken for the clay.
const FIRST_COLOUR: [u8; 3] = [178, 34, 34];

/// The painting brush's own state, in one field of `Hani`. The brush's,
/// and not the document's: nothing here is saved with a file.
#[derive(Debug)]
pub(super) struct PaintingState {
    /// sRGB.
    pub colour: [u8; 3],
    /// Whether the paint in hand is metal: a metallic paint of the rack,
    /// or one with its Chrome box ticked, taken up and its colour not
    /// changed since. What a decal's slot takes with the colour
    /// (`app/decal_slots.rs`); a brush lays metal by its layer's.
    pub metal: super::layers::Metal,
    /// Whether the paint in hand is a varnish, its finish COATS' own
    /// (`coats.varnish`): one of the rack taken up, or a Varnish layer
    /// chosen, and no colour chosen since. Kept while erasing, so that the
    /// varnish is in hand again when Paint is chosen (issue 240, found in
    /// review: it was dropped). See `app/layers.rs`.
    pub varnish: bool,
    pub opacity: f32,
    /// The way of painting last chosen. What the panel shows lit, and what
    /// the brush is, is [`Hani::mode_in_hand`], which follows the layer.
    pub mode: PaintMode,
    /// Whether the eyedropper is armed: the next press on the model takes
    /// the colour there.
    pub picking: bool,
    /// Whether the drag in progress began with the eyedropper, and so
    /// paints nothing.
    held_off: bool,
    /// How unlike the paint it began on a fill will still run over, in
    /// levels of 255.
    pub fill_like: u8,
    /// What the drag of a Fill under way has done so far.
    pub(super) poured: Poured,
    pub(super) stroke: PaintStroke,
    /// How many times a fill has been poured, taken or refused, for the
    /// tests.
    #[cfg(test)]
    pub(super) pours: usize,
    /// Stamps waiting for the shape to be read. See `app/shape_reading.rs`.
    pub(super) waiting: super::shape_reading::Waiting,
    /// The layers block's gesture under way. See `app/layers.rs`.
    pub layers: super::layers::LayersHeld,
    /// The racks of paints. See `app/rack.rs`.
    pub rack: super::rack::RackState,
    /// The airbrush. See `app/airbrush.rs`.
    pub airbrush: super::airbrush::AirbrushState,
    /// The one-click coats. See `app/coats.rs`.
    pub coats: super::coats::CoatsState,
    /// The Decal touch. See `app/decal.rs`.
    pub decal: super::decal::DecalState,
    /// The paint designer, when it is open. See `app/designer.rs`.
    pub designer: Option<super::designer::Designer>,
    /// How strongly washes and contrasts pool. See `app/pooling.rs`.
    pub pooling: f32,
    /// How far round a recess they pool: `app/pooling.rs`.
    pub pooling_reach: f32,
    /// How big a metallic paint's flakes are drawn, in millimetres:
    /// `app/pooling.rs`, kept beside the pooling.
    pub sparkle: f32,
}

/// What a drag of a Fill has done from its press: a fill at every event of
/// the pointer, and one status line for them all (issue 527).
#[derive(Debug, Clone, Default)]
pub(super) struct Poured {
    /// The voxels filled, by all of them.
    pub voxels: usize,
    /// Whether one of them stopped at the limit.
    pub at_the_limit: bool,
    /// The last status line that was theirs, to be cleared only while it
    /// still stands: another's words are left.
    pub said: super::status::Status,
    /// The last the memory ceiling itself refused, and where: refused for
    /// the rest of the drag. Flooding a large area again at each event, to
    /// refuse it again, held the pointer.
    pub refused: Option<(PastCeiling, hani_core::paint::fill::Area)>,
}

impl Default for PaintingState {
    fn default() -> Self {
        Self {
            colour: FIRST_COLOUR,
            metal: super::layers::Metal::No,
            varnish: false,
            opacity: 1.0,
            mode: PaintMode::default(),
            picking: false,
            held_off: false,
            fill_like: USUAL_LIKENESS,
            poured: Poured::default(),
            stroke: PaintStroke::new(),
            #[cfg(test)]
            pours: 0,
            waiting: Default::default(),
            layers: Default::default(),
            rack: Default::default(),
            airbrush: Default::default(),
            coats: Default::default(),
            decal: Default::default(),
            designer: None,
            // The usual: what the settings hold is read when the application
            // is built, from its places (`Hani::read_pooling`).
            pooling: hani_core::paint::occlusion::POOLING,
            pooling_reach: hani_core::paint::occlusion::POOLING_REACH,
            sparkle: hani_gpu::lights::FLAKE_SIZE,
        }
    }
}

impl PaintingState {
    /// What is on the brush, for a stroke in `direction`: the inverted
    /// direction takes paint off, whatever the mode.
    pub(super) fn pigment(&self, direction: BrushDirection) -> Pigment {
        let mode = match (direction, self.mode) {
            (BrushDirection::Subtract, _) | (_, PaintMode::Erase) => Mode::Erase,
            // A glaze is laid as paint is, on a layer whose blend is Glaze,
            // which tints whatever is under it: `Hani::suit_the_layer_to_the_brush`.
            (_, PaintMode::Paint | PaintMode::Glaze) => Mode::Paint,
        };
        Pigment { colour: self.colour, finish: self.coats.varnish, opacity: self.opacity, mode }
    }
}

/// What is on the brush: all that taking up a paint, a touch or a way of
/// painting sets. Kept from before one is taken up and put back where the
/// layer it wants is refused, so that what is in hand is always what a stroke
/// would lay (issue 607).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct OnTheBrush {
    colour: [u8; 3],
    metal: super::layers::Metal,
    varnish: bool,
    finish: hani_core::paint::Finish,
    touch: PaintTouch,
    mode: PaintMode,
}

fn swatch_colour(colour: [u8; 3]) -> iced::Color {
    iced::Color::from_rgb8(colour[0], colour[1], colour[2])
}

/// How a colour combines with what is under it: by the layer it goes on,
/// which follows it (`app/layers.rs`, `suit_the_layer_to_the_brush`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PaintMode {
    /// Covers: on a Normal layer.
    #[default]
    Paint,
    /// Tints what is under it: on a Glaze layer.
    Glaze,
    /// Takes paint off the active layer, whatever it is.
    Erase,
}

impl PaintMode {
    pub const ALL: [PaintMode; 3] = [PaintMode::Paint, PaintMode::Glaze, PaintMode::Erase];

    pub fn label(self) -> &'static str {
        match self {
            PaintMode::Paint => "Paint",
            PaintMode::Glaze => "Glaze",
            PaintMode::Erase => "Erase",
        }
    }
}

/// The colour brush's panel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PaintingMessage {
    /// The colour in hand, whole, as a swatch gives it.
    Colour([u8; 3]),
    /// One channel of it, as a slider gives it.
    Channel(usize, u8),
    /// How much of itself a full touch of the brush lays.
    Opacity(f32),
    Mode(PaintMode),
    /// How unlike the paint it began on a fill of colour will still run
    /// over, in levels of 255.
    FillLike(u8),
    /// Arm the eyedropper, or put it down again.
    PickArmed,
    /// Coat the whole body in the colour in hand.
    Coated,
    /// How strongly washes and contrasts pool, on every body. See
    /// `app/pooling.rs`.
    Pooling(f32),
    /// The pooling slider let go: keep it.
    PoolingKept,
    /// How far round a recess washes and contrasts pool.
    PoolingReach(f32),
    /// How big a metallic paint's flakes are, in millimetres: *Sparkle*.
    /// Kept with the pooling, on the same let go. See `app/pooling.rs`.
    Sparkle(f32),
}

/// How the paint brush is put to the model. See
/// [`hani_core::paint::catch`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PaintTouch {
    /// Everything under the brush: a base coat, or detail.
    #[default]
    Loaded,
    /// Only what stands up into a nearly dry brush.
    Drybrush,
    /// A speckle, as a dabbed sponge leaves.
    Sponge,
    /// Not a stroke at all: the paint is poured where the pointer is and
    /// runs until a line of the model stops it.
    Fill,
    /// A wash: laid where the brush goes, on a layer of the Wash blend,
    /// which pools it in the recesses by how shut in they are.
    Wash,
    /// A contrast paint: laid where the brush goes, on a layer of the
    /// Contrast blend, which tints by what is under it and pools.
    Contrast,
    /// Sprayed along the view while the button is held.
    /// See `app/airbrush.rs`.
    Airbrush,
    /// A picture dabbed on. See `app/decal.rs`.
    Decal,
    /// Lays no colour: draws the paint under the brush together. What Shift
    /// does under any touch in Paint. See `app/shift_smooths.rs` and
    /// [`hani_core::paint::smooth`].
    Smooth,
}

impl PaintTouch {
    pub const ALL: [PaintTouch; 9] = [
        PaintTouch::Loaded,
        PaintTouch::Wash,
        PaintTouch::Contrast,
        PaintTouch::Drybrush,
        PaintTouch::Sponge,
        PaintTouch::Fill,
        PaintTouch::Airbrush,
        PaintTouch::Decal,
        PaintTouch::Smooth,
    ];

    /// Whether a paint taken up that is put on in no way of its own puts
    /// this touch away for Loaded: a wash's and a contrast's, which want a
    /// layer of their own blend, and Smooth, which lays no paint.
    pub fn gives_way_to_a_paint(self) -> bool {
        matches!(self, PaintTouch::Wash | PaintTouch::Contrast | PaintTouch::Smooth)
    }

    pub fn label(self) -> &'static str {
        match self {
            PaintTouch::Wash => "Wash",
            PaintTouch::Contrast => "Contrast",
            PaintTouch::Loaded => "Loaded",
            PaintTouch::Drybrush => "Drybrush",
            PaintTouch::Sponge => "Sponge",
            PaintTouch::Fill => "Fill",
            PaintTouch::Airbrush => "Airbrush",
            PaintTouch::Decal => "Decal",
            PaintTouch::Smooth => "Smooth",
        }
    }
}

/// One setting of the drybrush or the sponge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TouchSetting {
    /// How lightly the drybrush has to touch to leave paint.
    DryCatch(f32),
    /// How broken into bristle lines its marks are.
    DryStreak(f32),
    /// The bristle marks' box: off is no streak, and on again is the
    /// streak it was unticked at (issue 269, item 8).
    DryMarks(bool),
    /// How wide one bristle's mark is, in millimetres.
    DryBristle(f32),
    /// How far the drybrush goes before it runs out, in millimetres. Zero is
    /// "never".
    DryLoad(f32),
    /// The share of a flat a sponge covers.
    SpongeDensity(f32),
    /// The size of one speck, in millimetres.
    SpongeGrain(f32),
    /// How much more of it lands on edges.
    SpongeEdges(f32),
    /// How far into a recess it reaches.
    SpongeReach(f32),
    /// How much it prefers what faces the light.
    SpongeLight(f32),
    SpongeFoam(hani_core::paint::catch::Foam),
    /// Whether a fill stops at creases, and at edges.
    FillStopsAtCreases(bool),
    FillStopsAtEdges(bool),
    /// How sharp a line has to be to stop one, as a share of a full crease.
    FillSharpness(f32),
}

/// How the paint brush touches the model, and the settings of that.
#[derive(Debug, Clone)]
pub enum PaintTouchMessage {
    /// How the paint brush touches the model: loaded, nearly dry, or a
    /// sponge. A setting of the brush, not of the document.
    Chosen(PaintTouch),
    /// One of the settings of the drybrush or the sponge.
    Changed(TouchSetting),
}

impl Hani {
    /// What a message of the touch does.
    pub(super) fn paint_touch_changed(&mut self, message: PaintTouchMessage) {
        match message {
            // The layer follows the touch: see `app/painting.rs`.
            PaintTouchMessage::Chosen(touch) => self.touch_chosen(touch),
            PaintTouchMessage::Changed(setting) => {
                self.catch.set(setting);
                // What a drybrush catches follows its Catch. See
                // `app/dry_preview.rs`.
                self.refresh_overlay();
            }
        }
    }

    /// What is on the brush now.
    pub(super) fn on_the_brush(&self) -> OnTheBrush {
        OnTheBrush {
            colour: self.painting.colour,
            metal: self.painting.metal,
            varnish: self.painting.varnish,
            finish: self.painting.coats.varnish,
            touch: self.catch.kind,
            mode: self.painting.mode,
        }
    }

    /// What was on the brush put back on it.
    pub(super) fn put_back_on_the_brush(&mut self, was: OnTheBrush) {
        self.painting.colour = was.colour;
        self.painting.metal = was.metal;
        self.painting.varnish = was.varnish;
        self.painting.coats.varnish = was.finish;
        self.catch.kind = was.touch;
        self.painting.mode = was.mode;
    }

    pub(super) fn painting_changed(&mut self, message: PaintingMessage) {
        match message {
            PaintingMessage::Colour(colour) => {
                self.take_up_colour(colour);
            }
            PaintingMessage::Channel(channel, level) => {
                let mut colour = self.painting.colour;
                if let Some(slot) = colour.get_mut(channel) {
                    *slot = level;
                }
                self.take_up_colour(colour);
            }
            PaintingMessage::Opacity(opacity) => {
                self.painting.opacity = OPACITY_SPEC.held(opacity);
            }
            PaintingMessage::Mode(mode) => {
                let was = self.on_the_brush();
                // What is lit is what is in hand: a layer chosen by hand, an
                // undo or another body may have changed the layer under the
                // brush since the touch was chosen (`Hani::touch_in_hand`).
                self.catch.kind = self.touch_in_hand();
                // Glaze chosen with a wash's or a contrast's touch in hand
                // is a brush again: the touch would otherwise want its own
                // layer, and Glaze would not light. Paint and Erase leave
                // the touch be. Until 2026-11-28 Paint dropped it too, so a
                // contrast paint erased with and then painted with again
                // went on as a plain paint, with Contrast unlit: the
                // maintainer found the buttons not saying what the paint
                // in hand was.
                if mode == PaintMode::Glaze
                    && matches!(self.catch.kind, PaintTouch::Wash | PaintTouch::Contrast)
                {
                    self.catch.kind = PaintTouch::Loaded;
                }
                // The layer follows the brush: see `app/layers.rs`. A varnish
                // in hand wants a Varnish layer, as when it was taken up.
                // A layer the ceiling refuses leaves the way of painting
                // and the touch as they were (`app/ceiling.rs`).
                self.painting.mode = mode;
                let refused = if mode == PaintMode::Paint && self.painting.varnish {
                    self.suit_the_layer_for_a_varnish()
                } else {
                    self.suit_the_layer_to_the_brush(None, None)
                };
                if refused {
                    self.put_back_on_the_brush(was);
                    return;
                }
                self.varnish_left_or_kept();
            }
            PaintingMessage::FillLike(levels) => self.painting.fill_like = levels,
            // Where the tool in hand picks no colour it is put down again
            // (`Hani::eyedropper_follows_the_tool`), and its button greyed.
            PaintingMessage::PickArmed => self.painting.picking = !self.painting.picking,
            PaintingMessage::Coated => self.coat_the_body_in_colour(),
            // See `app/pooling.rs`.
            PaintingMessage::Pooling(pooling) => self.pool(pooling),
            PaintingMessage::PoolingKept => self.pooling_kept(),
            PaintingMessage::PoolingReach(reach) => self.pool_reach(reach),
            PaintingMessage::Sparkle(size) => self.sparkle(size),
        }
    }

    /// Whether a press of the tool in hand asks the eyedropper: the paint
    /// brush's with any touch but Smooth, which lays no colour. Shift, which
    /// smooths while it is held, puts nothing down.
    fn picks_a_colour(&self) -> bool {
        use super::takes::ToolInHand as T;
        self.catch.kind != PaintTouch::Smooth
            && matches!(
                self.tool_in_hand_shift_aside(),
                T::PaintStroke { .. } | T::Fill | T::Airbrush | T::Decal
            )
    }

    /// An armed eyedropper goes down with the brush that would use it, after
    /// every message. Left armed under the mask, it was lit there and could
    /// not be put down, and the first stroke of the brush taken up again
    /// took a colour and painted nothing (issue 355).
    pub(super) fn eyedropper_follows_the_tool(&mut self) {
        if self.painting.picking && !self.picks_a_colour() {
            self.painting.picking = false;
        }
    }

    /// What the eyedropper does with a press at `point`, a world position
    /// on the active body's surface, and whether the drag is spoken for:
    /// `true` when nothing is to be painted by this pointer event.
    ///
    /// Asked before the stroke is armed, so that taking a colour is not an
    /// entry in the undo history.
    pub(super) fn eyedropper_takes(&mut self, point: Vec3, start: bool) -> bool {
        if start {
            self.painting.held_off = false;
        }
        if self.painting.picking {
            self.painting.picking = false;
            self.painting.held_off = true;
            self.pick_colour(point);
        }
        self.painting.held_off
    }

    /// The way of painting the brush in hand is, and the panel shows lit:
    /// Erase while erasing, and otherwise Glaze on a layer whose blend is
    /// Glaze and Paint on any other, so that it follows a layer chosen by
    /// hand in the layers block.
    pub(super) fn mode_in_hand(&self) -> PaintMode {
        if self.painting.mode == PaintMode::Erase {
            return PaintMode::Erase;
        }
        match self.doc.active_volume().layers().active_blend() {
            hani_core::paint::layers::Blend::Glaze => PaintMode::Glaze,
            _ => PaintMode::Paint,
        }
    }

    /// The touch shown as chosen, and whose settings are shown: the one
    /// chosen, except that Loaded, Wash and Contrast are three names for
    /// one way of touching, told apart only by the blend of the layer the
    /// paint goes on. So of those three the active layer says which: a
    /// wash's or a contrast's layer chosen by hand lights its button, and
    /// a contrast's touch left over a Normal layer by an undo, or by
    /// another body being taken up, does not light Contrast. While
    /// erasing no layer is asked for, and the touch chosen is kept as it
    /// is for when the erasing is done.
    pub(super) fn touch_in_hand(&self) -> PaintTouch {
        use hani_core::paint::layers::Blend;
        let film =
            matches!(self.catch.kind, PaintTouch::Loaded | PaintTouch::Wash | PaintTouch::Contrast);
        if !film || self.painting.mode == PaintMode::Erase {
            return self.catch.kind;
        }
        match self.doc.active_volume().layers().active_blend() {
            Blend::Wash => PaintTouch::Wash,
            Blend::Contrast => PaintTouch::Contrast,
            _ => PaintTouch::Loaded,
        }
    }

    /// The blend the brush in hand wants its layer to have, or nothing
    /// while erasing, which takes paint off whatever layer is active, and
    /// with the Smooth touch, which blends the paint of whatever one is. A
    /// wash's and a contrast's touch want their own; otherwise a glaze
    /// tints and wants a Glaze layer, and a paint covers and wants a
    /// Normal one.
    pub(super) fn blend_in_hand(&self) -> Option<hani_core::paint::layers::Blend> {
        use hani_core::paint::layers::Blend;
        match (self.painting.mode, self.catch.kind) {
            (PaintMode::Erase, _) | (_, PaintTouch::Smooth) => None,
            (_, PaintTouch::Wash) => Some(Blend::Wash),
            (_, PaintTouch::Contrast) => Some(Blend::Contrast),
            (PaintMode::Glaze, _) => Some(Blend::Glaze),
            (PaintMode::Paint, _) => Some(Blend::Normal),
        }
    }

    /// A touch chosen in the panel, and the layer suited to it: a wash or
    /// a contrast to a layer of its own blend, and any other touch back to
    /// the layer the way of painting in hand wants. Asked for by the
    /// maintainer on 2026-11-27; before, an ordinary touch after a contrast
    /// went on painting on the contrast's layer, as a film.
    ///
    /// A layer the memory ceiling refuses leaves the touch and the way of
    /// painting as they were (`app/ceiling.rs`): the layer a touch wants is
    /// known only from the touch, so it is set, asked, and put back.
    ///
    /// Smooth blends the paint of whatever layer is active and lays none,
    /// so choosing it moves no layer, and keeps the way of painting and what
    /// is in hand for the touch chosen after it.
    pub(super) fn touch_chosen(&mut self, touch: PaintTouch) {
        if touch == PaintTouch::Smooth {
            self.catch.kind = touch;
            return;
        }
        let was = self.on_the_brush();
        self.catch.kind = touch;
        self.painting.mode = self.mode_in_hand();
        if self.suit_the_layer_to_the_brush(None, None) {
            self.put_back_on_the_brush(was);
            return;
        }
        self.varnish_left_or_kept();
    }

    /// Take the colour of the paint at `point`.
    fn pick_colour(&mut self, point: Vec3) {
        let volume = self.doc.active_volume();
        let voxel = (point / volume.voxel_size()).round().as_ivec3();
        // What is seen there, every layer put together.
        let paint = volume.display_paint().at(voxel);
        if paint[3] == 0 {
            self.status = Status::refused("nothing is painted there to take a colour from");
            return;
        }
        // Said first, so that what the layer did is said over it.
        self.status = Status::told(format!(
            "took the colour {} {} {} from the model",
            paint[0], paint[1], paint[2]
        ));
        self.take_up_colour([paint[0], paint[1], paint[2]]);
    }

    /// Lay one stamp of the stroke in colour. `first` is whether this is the
    /// first stamp of the stroke.
    pub(super) fn lay_colour(
        &mut self,
        hand: &super::paint_hand::PaintHand,
        stamp: &Stamp,
        first: bool,
    ) {
        if first {
            self.painting.stroke.begin();
        }
        let lay = self.catch.lay(hand.pigment, stamp.centre, first);
        // Laid now, or kept until the shape under it is read. See
        // `app/shape_reading.rs`.
        self.lay_or_keep(hani_core::paint::stroke::WaitingStamp {
            brush: hand.brush,
            stamp: *stamp,
            lay,
            symmetry: hand.symmetry,
            centre: super::MIRROR_CENTRE,
        });
    }

    /// Pour the colour in hand onto the model at `point`, a world position
    /// on its surface, to run until the model's own lines stop it or the
    /// paint under it is no longer like the paint where it began.
    ///
    /// Called for every pointer event of a drag with the Fill touch
    /// chosen, so that dragging across several panels
    /// fills each as the pointer reaches it. The drag is one undo entry, and
    /// fills no place twice (`Volume::fill_colour`): paint of part opacity
    /// poured again at each event came to nearly whole.
    pub(super) fn pour_colour(&mut self, point: Vec3, direction: BrushDirection) {
        use hani_core::paint::fill::{Ended, Fill, Filled};
        if let Some((past, area)) = &self.painting.poured.refused
            && area.holds(self.doc.active_volume(), point)
        {
            let ended = Ended::PastTheCeiling(*past);
            return self.say_what_was_filled(Filled { ended, ..Filled::NOTHING });
        }
        let lines = self.fill_lines();
        let pigment = self.pigment(direction);
        let like = self.painting.fill_like;
        // What a fill adds is known once it has run, so it is poured under
        // the room beside a copy being written, and again if it was only the
        // copy that it had none for. See `app/ceiling.rs`.
        // What the ceiling itself has no room for is refused as it stands: to
        // run it over the body again would find the same (issue 747).
        let beside = Fill { room: self.room_beside_the_copies(), ..lines };
        let mut filled = self.poured(point, pigment, like, beside);
        if let Ended::PastTheCeiling(past) = filled.ended {
            if past.bytes <= self.ceiling {
                self.make_room_to_change(past.bytes - self.charged());
                filled = self.poured(point, pigment, like, lines);
            } else {
                let past = PastCeiling { ceiling: self.ceiling, ..past };
                filled.ended = Ended::PastTheCeiling(past);
            }
        }
        self.say_what_was_filled(filled);
    }

    /// One pour of the active body.
    fn poured(
        &mut self,
        point: Vec3,
        pigment: Pigment,
        like: u8,
        fill: hani_core::paint::fill::Fill,
    ) -> hani_core::paint::fill::Filled {
        #[cfg(test)]
        {
            self.painting.pours += 1;
        }
        self.doc.active_volume_mut().fill_colour(point, pigment, like, fill)
    }

    /// How alike to where it began the paint a fill runs through must be,
    /// added to the fill's block of the panel.
    pub(super) fn fill_likeness<'a>(
        &'a self,
        block: iced::widget::Column<'a, Message>,
    ) -> iced::widget::Column<'a, Message> {
        let like = self.painting.fill_like;
        // The whole of it is in Help, Paints.
        let tip = if self.on_a_varnish_layer() {
            "How near in coverage, over one finish; at 255, over every finish"
        } else {
            "How near in colour and coverage to where the fill began"
        };
        block.push(
            crate::ui::number(
                &self.drafts,
                "paint.fill_like",
                "Runs over paint within",
                f32::from(like),
                super::colour_field::LEVEL_SPEC,
                |levels| {
                    Message::Painting(PaintingMessage::FillLike(
                        super::colour_field::LEVEL_SPEC.held(levels).round() as u8,
                    ))
                },
            )
            .tip(tip),
        )
    }

    /// Lay the colour in hand over the whole of the active body, by the
    /// brush's opacity and in its mode, wherever the mask leaves it free
    /// and by as much as it does; on a Varnish layer, the varnish's finish
    /// at full strength (`Hani::pigment`). One undo entry.
    fn coat_the_body_in_colour(&mut self) {
        if self.doc.active_volume().world_bounds().is_none() || self.layer_refuses_paint() {
            return;
        }
        // Erase takes paint off and lays no brick. See `app/ceiling.rs`.
        if self.painting.mode != PaintMode::Erase {
            let change = hani_core::paint::growth::PaintChange::Laid(self.paintable());
            if self.no_room_to_paint("the coat", &change) {
                return;
            }
        }
        let pigment = self.pigment(BrushDirection::Add);
        self.arm_recorder();
        self.doc.active_volume_mut().coat(pigment);
        self.finish_stroke();
        self.remesh_dirty();
        self.status = Status::told("coated the body");
    }

    /// *Coat the body*'s tip: what the coat does, which two things decide
    /// (`Hani::pigment`, found in review of pull request 337).
    ///
    /// - The mode: Erase takes paint off, and Paint and Glaze both lay it
    ///   (a glaze is laid as paint is, on a Glaze layer). The touch, the
    ///   paint in hand (a metal, a varnish) and the Decal play no part,
    ///   but that Smooth greys the button ([`Hani::lays_no_colour`]).
    /// - The layer: on a Varnish layer the opacity is full, and what is
    ///   laid is the varnish's finish, not the colour. So the question is
    ///   the layer's and not [`Hani::lays_a_finish`]'s, which asks the touch
    ///   and the mode besides.
    pub(super) fn coat_tip(&self) -> &'static str {
        let erase = self.painting.mode == PaintMode::Erase;
        match (self.on_a_varnish_layer(), erase) {
            (false, false) => {
                "Lays this colour, mode and opacity over the whole body where the mask \
                 leaves it free"
            }
            (false, true) => {
                "Takes this layer's paint off the whole body by this opacity, where the mask \
                 leaves it free"
            }
            (true, false) => {
                "Lays the varnish's finish at full strength over the whole body where the \
                 mask leaves it free"
            }
            (true, true) => {
                "Takes this layer's varnish off the whole body at full strength, where the \
                 mask leaves it free"
            }
        }
    }

    /// The colour brush in the Space card: what it does, how it touches,
    /// the colour, and how much of it, in the room a card has (no touch's
    /// settings). The dock draws these in PAINT IN HAND, TOUCH and SIZE on
    /// Paint's Tool tab (issue 270, piece 4): see [`Hani::paint_in_hand`].
    /// The opacity is the bar's, drawn as `opacity` says (`Hani::takes`):
    /// greyed for a decal in its own colours.
    pub(super) fn colour_picker(&self, opacity: super::takes::State) -> Element<'_, Message> {
        column![self.paint_modes(), self.touch_picker(false), self.colour_in_hand()]
            .push(self.weight(opacity))
            .spacing(theme::S2)
            .into()
    }

    /// PAINT IN HAND, first on Paint's Tool tab under the head row, with the
    /// paint brush or the mask in hand (issue 270, piece 4): what the brush does,
    /// the colour in hand, *flat colour, no light* and *Coat the body*. Its
    /// touch is TOUCH, under it, and its opacity is SIZE's, so that no draft
    /// key is drawn twice on the tab (issue 348); with the mask in hand SIZE
    /// has the mask's strength, and the opacity *Coat the body* lays by is
    /// here (issue 355). It was on the Library tab under RACK.
    pub(super) fn paint_in_hand(&self) -> Element<'_, Message> {
        // The colour's sliders and the mixer are in the paint designer
        // (`app/designer.rs`), opened from the rack.
        column![
            self.paint_modes(),
            self.colour_in_hand(),
            checkbox(self.flat_paint)
                .label("flat colour, no light")
                .on_toggle(|_| Message::View(ViewMessage::FlatPaintToggled))
                .text_size(theme::LABEL_SIZE),
            (self.tool == super::Tool::Mask).then(|| {
                let greyed = self
                    .lays_no_colour()
                    .or(self.on_a_varnish_layer().then_some(super::takes::why::VARNISH_UNWEIGHED));
                self.opacity_number(greyed)
            }),
            crate::ui::tip_unless(
                button(text("Coat the body").size(theme::LABEL_SIZE))
                    .style(theme::tool_button)
                    .on_press_maybe(
                        self.lays_no_colour()
                            .is_none()
                            .then_some(Message::Painting(PaintingMessage::Coated)),
                    ),
                self.coat_tip(),
                self.lays_no_colour(),
            ),
        ]
        .spacing(theme::S2)
        .into()
    }

    /// Why the ways of painting, the colour in hand and *Coat the body* are
    /// greyed (`Hani::why_greyed`): with the Smooth touch chosen, which
    /// reads none of them. Not under Shift, as the rest of the tab stays
    /// the tool in hand's.
    fn lays_no_colour(&self) -> Option<&'static str> {
        self.greyed_why(self.catch.kind == PaintTouch::Smooth, Greyable::Colour)
    }

    /// The ways of painting, one lit.
    fn paint_modes(&self) -> Element<'_, Message> {
        let greyed = self.lays_no_colour();
        PaintMode::ALL
            .into_iter()
            .fold(row![].spacing(theme::S1), |assembled, mode| {
                assembled.push(crate::ui::tip_unless(
                    button(text(mode.label()).size(theme::LABEL_SIZE))
                        .width(Length::Fill)
                        .style(match (mode == self.mode_in_hand(), greyed) {
                            (true, None) => theme::tool_button_active,
                            (true, Some(_)) => theme::tool_button_lit_greyed,
                            (false, _) => theme::tool_button,
                        })
                        .on_press_maybe(
                            greyed
                                .is_none()
                                .then_some(Message::Painting(PaintingMessage::Mode(mode))),
                        ),
                    super::tips::paint_mode(mode),
                    greyed,
                ))
            })
            .into()
    }

    /// The colour in hand: its swatch, which makes a new paint of it, its
    /// numbers, and *Pick from model*.
    fn colour_in_hand(&self) -> Element<'_, Message> {
        let reading = |label: String| text(label).size(theme::LABEL_SIZE).color(theme::TEXT_DIM);
        let painting = &self.painting;
        let colour = painting.colour;

        // On a Varnish layer a stroke lays the varnish's finish and not
        // this colour: what is in hand says so (issue 240, found in review).
        let varnish = self.lays_a_finish().then_some(painting.coats.varnish);
        let new_paint_tip = if varnish.is_some() {
            "Varnish in hand, on a Varnish layer; New paint from the colour"
        } else {
            "New paint from this colour"
        };
        // The same component as every icon in a button; a varnish's picture
        // is made at the pixels the screen has.
        let swatch_button = match varnish {
            Some(finish) => crate::ui::picture_button(
                self.pictures.paints.of_paint(
                    colour,
                    crate::paint_index::Kind::Varnish,
                    false,
                    finish,
                    self.picture_pixels(18),
                    painting.pooling,
                ),
                28.0,
                18.0,
                new_paint_tip,
            ),
            None => crate::ui::swatch_button(swatch_colour(colour), 28.0, 18.0, new_paint_tip),
        }
        .fitted(2.0)
        .greyed(self.lays_no_colour())
        .on_press(Message::Designer(crate::app::DesignerMessage::New));
        // The button is as wide as the row will let it be and no wider: at
        // its own width, beside three three-digit numbers, its label broke
        // onto a second line. Seen on a screen.
        row![
            swatch_button,
            reading(match varnish {
                Some(finish) => format!("{} varnish", finish.label()),
                None => format!("{:3} {:3} {:3}", colour[0], colour[1], colour[2]),
            }),
            crate::ui::tip_unless(
                button(text("Pick from model").size(theme::LABEL_SIZE))
                    .width(Length::Fill)
                    .style(if painting.picking {
                        theme::tool_button_active
                    } else {
                        theme::tool_button
                    })
                    .on_press_maybe(
                        self.picks_a_colour()
                            .then_some(Message::Painting(PaintingMessage::PickArmed)),
                    ),
                "Click the model to take the colour there, with the brush in hand",
                self.lays_no_colour(),
            ),
        ]
        .spacing(theme::S2)
        .align_y(Alignment::Center)
        .into()
    }
}

/// The colour brush done the way a user does it: messages and pointer
/// events in, and the body's paint looked at afterwards.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::{most_covered, painted};
    use crate::app::{
        BrushMessage, ExportFormat, LayersMessage, RackMessage, Rail, Workspace, WorkspaceMessage,
    };
    use crate::message::{PointerButton, PointerEvent};
    use glam::IVec3;
    use hani_core::BrushKind;
    use hani_core::paint::field::Rgba;
    use hani_core::paint::field::{BARE, PaintField};
    use hani_core::paint::layers::Holds;
    use hani_core::paint::stroke::laid;
    use hani_core::testing::Scratch;
    use iced::Vector;

    const SIZE: Vector = Vector { x: 800.0, y: 600.0 };
    const CENTRE: Vector = Vector { x: 400.0, y: 300.0 };

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    fn set(app: &mut Hani, message: PaintingMessage) {
        update(app, Message::Painting(message));
    }

    /// The application with the paint brush in hand, as it starts: in
    /// colour.
    fn app() -> Hani {
        set_up(Hani::with_tablet(crate::tablet::Tablet::inert()))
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

    fn press(app: &mut Hani, at: Vector) {
        update(
            app,
            Message::Pointer(PointerEvent::Pressed {
                button: PointerButton::Left,
                position: at,
                size: SIZE,
            }),
        );
    }

    fn drag_to(app: &mut Hani, at: Vector) {
        update(app, Message::Pointer(PointerEvent::Moved { position: at, size: SIZE }));
    }

    fn release(app: &mut Hani) {
        update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
    }

    /// A short drag across the middle of the model, there and back.
    fn stroke(app: &mut Hani) {
        press(app, CENTRE);
        for step in [20.0, 40.0, 20.0, 0.0] {
            drag_to(app, Vector::new(CENTRE.x + step, CENTRE.y));
        }
        release(app);
    }

    /// A drag lays the colour in hand, with a soft edge, on the paint and
    /// on nothing else, and it is one step of the undo history.
    #[test]
    fn a_drag_lays_the_colour_in_hand_and_is_one_undo() {
        let mut app = app();
        set(&mut app, PaintingMessage::Colour([30, 90, 200]));
        let field_before = app.doc.active_volume().stats().dense_bricks;
        assert!(painted(&app).is_empty());

        stroke(&mut app);
        let paint = painted(&app);
        assert!(paint.len() > 500, "the drag painted {} voxels", paint.len());
        assert!(paint.iter().all(|rgba| rgba[..3] == [30, 90, 200]), "another colour was laid");
        let soft = paint.iter().filter(|rgba| rgba[3] < 200).count();
        assert!(most_covered(&paint) == 255 && soft > 50, "no soft edge: {soft} voxels of it");
        assert!(app.unsaved, "a stroke of paint did not mark the document unsaved");
        let stats = app.doc.active_volume().stats();
        assert_eq!(stats.dense_bricks, field_before, "paint changed the field");
        assert!(app.perf.dirty_bricks > 0, "nothing was made again to be drawn");

        update(&mut app, Message::Undo);
        assert!(painted(&app).is_empty(), "undo left paint on the body");
        update(&mut app, Message::Redo);
        assert!(painted(&app) == paint, "redo did not put the same paint back");
        update(&mut app, Message::Undo);
        assert!(!app.history.can_undo(), "one drag was more than one step");
    }

    /// A stroke that goes over itself lays one coat, and a second stroke
    /// lays a second.
    #[test]
    fn a_stroke_is_one_coat_and_a_second_stroke_a_second() {
        let mut app = app();
        set(&mut app, PaintingMessage::Opacity(0.5));
        stroke(&mut app);
        let once = most_covered(&painted(&app));
        assert_eq!(once, 128, "half a coat, there and back in one stroke, is {once}");
        stroke(&mut app);
        let twice = most_covered(&painted(&app));
        assert_eq!(twice, 192, "a second half coat over the first is {twice}");
    }

    /// Ctrl takes paint off, and so does the Erase
    /// mode with nothing held. Neither leaves another colour behind.
    #[test]
    fn ctrl_and_the_erase_mode_take_paint_off() {
        for with_ctrl in [true, false] {
            let mut app = app();
            set(&mut app, PaintingMessage::Coated);
            let coated = painted(&app);
            assert!(coated.len() > 10_000 && coated.iter().all(|rgba| rgba[3] == 255));

            if with_ctrl {
                app.control = true;
            } else {
                set(&mut app, PaintingMessage::Mode(PaintMode::Erase));
            }
            stroke(&mut app);
            let after = painted(&app);
            // Thinned under the brush's soft edge, and all but gone in the
            // middle of it.
            let thinned = after.iter().filter(|rgba| rgba[3] < 255).count();
            let least = after.iter().map(|rgba| rgba[3]).min().unwrap_or(0);
            assert!(after.len() <= coated.len() && thinned > 500, "{thinned} voxels thinned");
            assert!(least < 30, "the middle of the eraser left {least} of 255");
            assert!(after.iter().all(|rgba| rgba[..3] == coated[0][..3]), "erasing laid a colour");
        }
    }

    /// The eyedropper takes the colour under the pointer, paints nothing
    /// with the press that took it, is not a step of the history, and is
    /// put down again once it has been used.
    #[test]
    fn the_eyedropper_takes_a_colour_and_paints_nothing() {
        let mut app = app();
        set(&mut app, PaintingMessage::Colour([200, 160, 20]));
        set(&mut app, PaintingMessage::Coated);
        set(&mut app, PaintingMessage::Colour([10, 10, 10]));
        let before = painted(&app);
        let history = app.history.stats();

        set(&mut app, PaintingMessage::PickArmed);
        assert!(app.painting.picking);
        stroke(&mut app);
        assert_eq!(app.painting.colour, [200, 160, 20], "the colour was not taken");
        assert!(!app.painting.picking, "the eyedropper is still armed");
        assert!(painted(&app) == before, "the press that took a colour painted");
        assert_eq!(app.history.stats(), history, "taking a colour is in the undo history");

        // The next press is a stroke again. An eraser's, so that it shows:
        // the colour taken, over a full coat of itself, would change
        // nothing and be no step at all.
        set(&mut app, PaintingMessage::Mode(PaintMode::Erase));
        stroke(&mut app);
        assert_ne!(app.history.stats(), history, "the press after was held off too");
        assert!(painted(&app) != before);

        // On bare clay there is nothing to take, and the brush keeps what
        // it has. Armed twice is put down.
        let mut app = self::app();
        set(&mut app, PaintingMessage::PickArmed);
        stroke(&mut app);
        assert_eq!(app.painting.colour, PaintingState::default().colour);
        assert!(app.status.contains("nothing is painted there"), "{}", app.status);
        set(&mut app, PaintingMessage::PickArmed);
        set(&mut app, PaintingMessage::PickArmed);
        assert!(!app.painting.picking);
    }

    /// With the mask in hand PAINT IN HAND is drawn, but a mask stroke never
    /// asks the eyedropper, so *Pick from model* is refused there; taken up
    /// again with the paint brush it arms (the review of pull request 354).
    #[test]
    fn the_eyedropper_is_not_armed_with_the_mask_in_hand() {
        let mut app = app();
        drop(app.update(Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint))));
        drop(app.update(Message::RailChosen(Rail::Mask)));
        assert_eq!(app.tool, super::super::Tool::Mask);
        set(&mut app, PaintingMessage::PickArmed);
        assert!(!app.painting.picking, "the eyedropper was armed with the mask in hand");
        drop(app.update(Message::RailChosen(Rail::Paint)));
        set(&mut app, PaintingMessage::PickArmed);
        assert!(app.painting.picking, "the eyedropper is refused with the brush in hand");
    }

    /// An armed eyedropper goes down with the paint brush, by whatever takes
    /// its place, so that the brush taken up again paints: the mask, the
    /// ruler, another workspace, Smooth. Shift held and let go, and another
    /// touch, leave it armed (issue 355: under the mask it stayed lit and
    /// could not be put down).
    #[test]
    fn an_armed_eyedropper_goes_down_with_the_paint_brush() {
        let ways: [(&str, Message, bool); 6] = [
            ("the mask", Message::RailChosen(Rail::Mask), false),
            ("the ruler", Message::RailChosen(Rail::Measure), false),
            ("Sculpt", Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)), false),
            ("Smooth", Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Smooth)), false),
            ("Sponge", Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Sponge)), true),
            ("a mode", Message::Painting(PaintingMessage::Mode(PaintMode::Erase)), true),
        ];
        for (what, message, stays) in ways {
            // Not `app`, which leaves the paint brush in hand in Sculpt.
            let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
            set(&mut app, PaintingMessage::PickArmed);
            assert!(app.painting.picking, "{what}: not armed");
            for shift in [true, false] {
                let modifiers = PointerEvent::Modifiers { shift, control: false, alt: false };
                update(&mut app, Message::Pointer(modifiers));
            }
            assert!(app.painting.picking, "{what}: Shift put it down");
            update(&mut app, message);
            assert_eq!(app.painting.picking, stays, "after {what}");
            set(&mut app, PaintingMessage::PickArmed);
            assert!(!app.painting.picking, "armed with {what} in hand");
        }
    }

    /// Coat the body lays the colour by the brush's opacity, as much as the
    /// mask leaves free, in one step.
    #[test]
    fn coat_the_body_goes_by_the_opacity_and_the_mask() {
        let mut app = app();
        set(&mut app, PaintingMessage::Opacity(0.5));
        // Protect the half of the body where x is negative.
        let volume = app.doc.active_volume_mut();
        let (low, high) = volume.world_bounds().expect("a body");
        let (lo, hi) = volume.voxel_bounds(low, high);
        volume.edit_mask(lo, hi, |_, at, _| if at.x < 0.0 { hani_core::PROTECTED } else { 0 });
        set(&mut app, PaintingMessage::Coated);

        let volume = app.doc.active_volume();
        let (mut free, mut held) = (0, 0);
        for coord in volume.brick_coords() {
            let origin = coord.origin();
            for index in 0..32 * 32 * 32 {
                let cell = origin + IVec3::new(index % 32, (index / 32) % 32, index / 1024);
                if !PaintField::paintable(volume.sample_voxel(cell)) {
                    continue;
                }
                let rgba = volume.paint().at(cell);
                if cell.x < 0 {
                    assert_eq!(rgba, BARE, "paint under the mask at {cell}");
                    held += 1;
                } else {
                    assert_eq!(rgba[3], 128, "half a coat at {cell} is {rgba:?}");
                    free += 1;
                }
            }
        }
        assert!(free > 10_000 && held > 10_000, "{free} free and {held} protected");
        update(&mut app, Message::Undo);
        assert!(painted(&app).is_empty(), "the coat was more than one step");
    }

    /// Coat the body takes the colour, the mode and the opacity and no
    /// touch: under a drybrush or a sponge it lays what a loaded brush
    /// lays, all of it, where a stroke with either would leave gaps. Its
    /// tip said "in this mode and touch" (issue 269, item 1).
    #[test]
    fn coat_the_body_lays_no_touch() {
        let coated_with = |touch: PaintTouch| {
            let mut app = app();
            set(&mut app, PaintingMessage::Colour([120, 40, 200]));
            update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(touch)));
            set(&mut app, PaintingMessage::Coated);
            painted(&app)
        };
        let loaded = coated_with(PaintTouch::Loaded);
        assert!(loaded.len() > 10_000 && loaded.iter().all(|rgba| *rgba == [120, 40, 200, 255]));
        for touch in [PaintTouch::Drybrush, PaintTouch::Sponge] {
            assert_eq!(coated_with(touch), loaded, "a coat under {touch:?} was not a full coat");
        }
    }

    /// *Coat the body*'s tip says what the coat then does, read from the
    /// active layer's texels before and after it, in every case the button
    /// can be pressed in that changes what it does or might be thought to:
    /// each mode (Paint, Glaze, Erase), each kind of layer (paint, Varnish)
    /// and each kind of paint in hand (a colour, a metal, a varnish on a
    /// paint layer, the Decal touch). The tip names the colour and the
    /// opacity exactly when the colour is laid by the opacity, the finish
    /// exactly when the varnish's is laid at full strength, and taking
    /// paint off exactly when it does, by the opacity on a paint layer and
    /// all of it on a Varnish layer. It said the colour and the opacity on
    /// a Varnish layer, and that it lays, in Erase (found in review of pull
    /// request 337).
    #[test]
    fn the_coat_tip_says_what_the_coat_lays() {
        use crate::paint_index::{Kind, index};
        use hani_core::paint::layers::Blend;
        use std::collections::BTreeSet;
        let take_up = |app: &mut Hani, kind: Kind| {
            let at = index().iter().position(|paint| paint.kind == kind).expect("in the index");
            update(app, Message::Rack(RackMessage::Tried(at)));
        };
        let varnish_layer = |app: &mut Hani| {
            update(app, Message::Layers(LayersMessage::Added));
            let top = app.doc.active_volume().layers().active();
            update(app, Message::Layers(LayersMessage::Blended(top, Blend::Varnish)));
        };
        let mode = |app: &mut Hani, mode: PaintMode| set(app, PaintingMessage::Mode(mode));
        let coat = |app: &mut Hani| set(app, PaintingMessage::Coated);
        // Each case's road to the press, and whether it ends on a Varnish
        // layer and in Erase. An Erase case coats in Paint first, so that
        // there is something to take off.
        // A varnish in hand on a paint layer is had only while erasing:
        // another layer or another body puts it down, and Paint with it in
        // hand suits the layer to it (`Hani::varnish_follows_the_layer`).
        type Road = Box<dyn Fn(&mut Hani)>;
        let cases: [(&str, bool, bool, Road); 13] = [
            ("a colour", false, false, Box::new(|_: &mut Hani| {})),
            ("a glaze", false, false, Box::new(move |app: &mut Hani| mode(app, PaintMode::Glaze))),
            (
                "the Decal",
                false,
                false,
                Box::new(|app: &mut Hani| {
                    update(app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Decal)));
                }),
            ),
            ("a metal", false, false, Box::new(move |app: &mut Hani| take_up(app, Kind::Metallic))),
            (
                "Erase",
                false,
                true,
                Box::new(move |app: &mut Hani| {
                    coat(app);
                    mode(app, PaintMode::Erase);
                }),
            ),
            (
                "Erase, a metal",
                false,
                true,
                Box::new(move |app: &mut Hani| {
                    take_up(app, Kind::Metallic);
                    coat(app);
                    mode(app, PaintMode::Erase);
                }),
            ),
            (
                "Erase, a varnish in hand",
                false,
                true,
                Box::new(move |app: &mut Hani| {
                    coat(app);
                    mode(app, PaintMode::Erase);
                    take_up(app, Kind::Varnish);
                }),
            ),
            ("a Varnish layer", true, false, Box::new(varnish_layer)),
            (
                "a Varnish layer, the Decal",
                true,
                false,
                Box::new(move |app: &mut Hani| {
                    update(app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Decal)));
                    varnish_layer(app);
                }),
            ),
            (
                "a varnish taken up",
                true,
                false,
                Box::new(move |app: &mut Hani| {
                    take_up(app, Kind::Varnish);
                }),
            ),
            (
                "a Varnish layer, a glaze",
                true,
                false,
                Box::new(move |app: &mut Hani| {
                    mode(app, PaintMode::Glaze);
                    varnish_layer(app);
                }),
            ),
            (
                "a Varnish layer, Erase",
                true,
                true,
                Box::new(move |app: &mut Hani| {
                    varnish_layer(app);
                    coat(app);
                    mode(app, PaintMode::Erase);
                }),
            ),
            (
                "a Varnish layer, the Decal, Erase",
                true,
                true,
                Box::new(move |app: &mut Hani| {
                    update(app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Decal)));
                    varnish_layer(app);
                    coat(app);
                    mode(app, PaintMode::Erase);
                }),
            ),
        ];
        let mut arms = BTreeSet::new();
        for (name, on_varnish, erasing, setup) in cases {
            let mut app = app_on_a_small_ball();
            set(&mut app, PaintingMessage::Colour([120, 40, 200]));
            set(&mut app, PaintingMessage::Opacity(0.3));
            setup(&mut app);
            // A paint taken up may have changed the opacity; the coat is
            // read at 0.3 whatever the road.
            assert!((app.painting.opacity - 0.3).abs() < 1e-6, "{name}");
            assert_eq!(app.on_a_varnish_layer(), on_varnish, "{name}");
            assert_eq!(app.painting.mode == PaintMode::Erase, erasing, "{name}");
            // The paint in hand is what the case says it is.
            // (A Varnish layer puts its varnish in hand, by whatever road.)
            if name.contains("a varnish") {
                assert!(app.painting.varnish, "{name}");
            }
            let metal = app.painting.metal != super::super::layers::Metal::No;
            assert_eq!(metal, name.contains("metal"), "{name}");
            let decal = app.catch.kind == PaintTouch::Decal;
            assert_eq!(decal, name.contains("Decal"), "{name}");
            let held_now = |app: &Hani| -> BTreeSet<Rgba> {
                let active = app.doc.active_volume().layers().active();
                held(app, active).into_iter().map(|(_, rgba)| rgba).collect()
            };
            let before = held_now(&app);
            let colour = app.painting.colour;
            let finish = app.painting.coats.varnish.code();
            let tip = app.coat_tip();
            coat(&mut app);
            let after = held_now(&app);

            let by_opacity = (0.3_f32 * 255.0).round() as u8;
            let laid_the_colour = before.is_empty()
                && after == BTreeSet::from([[colour[0], colour[1], colour[2], by_opacity]]);
            let laid_the_finish =
                before.is_empty() && after == BTreeSet::from([[finish, 0, 0, 255]]);
            // Erased by the opacity: the same texels, each left at 0.7 of
            // its alpha, to the byte's rounding.
            let off_by_opacity = !before.is_empty()
                && after.len() == before.len()
                && before.iter().zip(&after).all(|(was, now)| {
                    was[..3] == now[..3]
                        && (f32::from(was[3]) * 0.7 - f32::from(now[3])).abs() <= 1.0
                });
            let all_off = !before.is_empty() && after.is_empty();
            let case = format!("{name}: {tip:?}, {before:?} to {after:?}");
            assert_eq!(
                [laid_the_colour, laid_the_finish, off_by_opacity, all_off]
                    .iter()
                    .filter(|done| **done)
                    .count(),
                1,
                "the coat did none of the four, or two: {case}"
            );
            assert_eq!(tip.starts_with("Lays"), laid_the_colour || laid_the_finish, "{case}");
            assert_eq!(tip.contains("off"), off_by_opacity || all_off, "{case}");
            assert_eq!(tip.contains("colour"), laid_the_colour, "{case}");
            assert_eq!(tip.contains("finish"), laid_the_finish, "{case}");
            assert_eq!(tip.contains("opacity"), laid_the_colour || off_by_opacity, "{case}");
            assert_eq!(tip.contains("full strength"), laid_the_finish || all_off, "{case}");
            assert!(tip.contains("where the mask leaves it free"), "{case}");
            arms.insert(tip);
        }
        assert_eq!(arms.len(), 4, "a case for each of the tip's four arms");
    }

    /// How the brush touches reaches the stroke: a sponge leaves gaps a
    /// loaded brush does not, and a wash on a ball, which has no creases,
    /// leaves what a wash leaves on a flat.
    #[test]
    fn the_touch_chosen_is_the_touch_laid() {
        let laid_with = |touch: PaintTouch| {
            let mut app = app();
            update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(touch)));
            stroke(&mut app);
            painted(&app)
        };
        let loaded = laid_with(PaintTouch::Loaded);
        let sponged = laid_with(PaintTouch::Sponge);
        assert!(
            sponged.len() * 4 < loaded.len() * 3 && sponged.len() * 10 > loaded.len(),
            "a sponge painted {} voxels and a loaded brush {}",
            sponged.len(),
            loaded.len()
        );
        // A wash and a contrast are laid as the brush goes, on a layer of
        // their own blend, which does the pooling.
        for (touch, blend) in [
            (PaintTouch::Wash, hani_core::paint::layers::Blend::Wash),
            (PaintTouch::Contrast, hani_core::paint::layers::Blend::Contrast),
        ] {
            let mut app = app();
            update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(touch)));
            let layers = app.doc.active_volume().layers();
            assert_eq!(layers.metas()[layers.active()].blend, blend, "{touch:?}");
            stroke(&mut app);
            assert!(!painted(&app).is_empty(), "{touch:?} laid nothing");
        }
    }

    /// A click with the Fill touch pours the colour over the paint it lands
    /// on and paint like it, and stops at paint that is not; told that
    /// anything is alike, it takes the body. Each click is one undo.
    #[test]
    fn a_fill_pours_the_colour_over_paint_like_where_it_landed() {
        let click = |app: &mut Hani| {
            press(app, CENTRE);
            release(app);
        };
        // On bare clay, on a ball with no lines to stop it: as much of it
        // as one click may flood, and the status line says that is why it
        // stopped.
        let mut app = app();
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Fill)));
        set(&mut app, PaintingMessage::Colour([30, 90, 200]));
        click(&mut app);
        let all = painted(&app);
        assert!(all.len() > 100_000, "a fill of a bare ball painted {} voxels", all.len());
        assert!(all.iter().all(|rgba| *rgba == [30, 90, 200, 255]));
        assert!(app.status.contains("the fill stopped at"), "{}", app.status);
        update(&mut app, Message::Undo);
        assert!(painted(&app).is_empty(), "a fill was more than one step");

        // On a stroke of blue across bare clay: the stroke, and not the
        // clay round it.
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Loaded)));
        update(&mut app, Message::Brush(BrushMessage::Falloff(hani_core::FalloffCurve::Wide)));
        stroke(&mut app);
        let blue = painted(&app).len();
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Fill)));
        set(&mut app, PaintingMessage::Colour([200, 30, 20]));
        click(&mut app);
        let after = painted(&app);
        let red = after.iter().filter(|rgba| rgba[..3] == [200, 30, 20]).count();
        assert_eq!(after.len(), blue, "a fill begun on paint ran onto the clay");
        assert!(red > 300 && red < blue, "{red} of the stroke's {blue} voxels turned red");

        // Told that anything is alike: everything.
        set(&mut app, PaintingMessage::FillLike(255));
        set(&mut app, PaintingMessage::Colour([20, 160, 40]));
        click(&mut app);
        let green = painted(&app).iter().filter(|rgba| **rgba == [20, 160, 40, 255]).count();
        assert!(green > 100_000, "a fill over anything painted {green} voxels");
    }

    /// Issue 431. A Fill begun inside the masked region, at half protection
    /// or more and short of whole, lays nothing, and the status line says
    /// the mask is why; begun beside the stroke it fills up to it.
    #[test]
    fn a_fill_begun_on_the_mask_lays_nothing_and_says_so() {
        let click = |app: &mut Hani, at: Vector| {
            press(app, at);
            release(app);
        };
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        update(&mut app, Message::ToolChanged(super::super::Tool::Mask));
        update(&mut app, Message::Brush(BrushMessage::Strength(0.7)));
        press(&mut app, CENTRE);
        for step in [20.0, 40.0] {
            drag_to(&mut app, Vector::new(CENTRE.x + step, CENTRE.y));
        }
        release(&mut app);
        let seed = app.surface_under(glam::Vec2::new(CENTRE.x, CENTRE.y)).expect("the model");
        let cell = (seed / app.doc.voxel_size()).round().as_ivec3();
        let protection = app.doc.active_volume().mask().at(cell);
        assert!(
            (128..hani_core::PROTECTED).contains(&protection),
            "the stroke left {protection} under the click"
        );

        update(&mut app, Message::ToolChanged(super::super::Tool::Sculpt));
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Fill)));
        set(&mut app, PaintingMessage::Colour([30, 90, 200]));
        click(&mut app, CENTRE);
        assert!(painted(&app).is_empty(), "a fill begun on the mask laid paint");
        assert!(
            app.status.starts_with("a fill stops where the mask is half or more"),
            "{}",
            app.status
        );

        click(&mut app, Vector::new(CENTRE.x, CENTRE.y - 120.0));
        assert!(!painted(&app).is_empty(), "a fill beside the mask laid nothing");
        assert!(
            app.status.starts_with("filled") || app.status.contains("the fill stopped at"),
            "{}",
            app.status
        );
    }

    /// A stroke of the mask round the middle of the ball, as far out as
    /// `RING`, by the pointer, at `strength`; then the Fill in hand.
    fn ringed(strength: f32) -> Hani {
        let mut app = app();
        update(&mut app, Message::ToolChanged(super::super::Tool::Mask));
        update(&mut app, Message::Brush(BrushMessage::Radius(3.0)));
        update(&mut app, Message::Brush(BrushMessage::Strength(strength)));
        let at = |step: i32| {
            let turn = step as f32 / 60.0 * std::f32::consts::TAU;
            Vector::new(CENTRE.x + RING * turn.cos(), CENTRE.y + RING * turn.sin())
        };
        press(&mut app, at(0));
        for step in 1..=61 {
            drag_to(&mut app, at(step));
        }
        release(&mut app);
        update(&mut app, Message::ToolChanged(super::super::Tool::Sculpt));
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Fill)));
        app
    }

    const RING: f32 = 80.0;

    /// Issue 527. A ring drawn with the pointer that is over half all along
    /// walls a Fill, and one under it lets the Fill out. That the tint steps
    /// at that line is `offscreen.rs`'s to say, in the renderer.
    #[test]
    fn a_ring_drawn_by_the_pointer_walls_a_fill_when_it_is_over_half() {
        for (strength, walls) in [(1.0, true), (0.6, true), (0.4, false)] {
            let mut app = ringed(strength);
            press(&mut app, CENTRE);
            release(&mut app);
            let far = app.surface_under(glam::Vec2::new(CENTRE.x, CENTRE.y - 125.0)).unwrap();
            let far = (far / app.doc.voxel_size()).round().as_ivec3();
            let out = app.doc.active_volume().paint().at(far)[3] > 0;
            assert!(painted(&app).len() > 1000, "{strength}: {}", app.status);
            assert_eq!(out, !walls, "a ring at {strength}: {}", app.status);
        }
    }

    /// Issue 527. A Fill dragged from free ground onto the mask says in one
    /// status what it filled, all together, and that the mask is here; off
    /// the mask again, what it filled alone. A press on the mask that is
    /// dragged off it ends the same way. The next click says its own and
    /// nothing of the drag.
    #[test]
    fn a_fill_dragged_onto_the_mask_ends_with_one_status_that_says_both() {
        let mut app = ringed(1.0);
        press(&mut app, CENTRE);
        let inside = painted(&app).len();
        assert_eq!(app.status, format!("filled {inside} voxels"));
        drag_to(&mut app, Vector::new(CENTRE.x, CENTRE.y - RING));
        update(&mut app, Message::Frame);
        let on_it = format!(
            "filled {inside} voxels; a fill stops where the mask is half or more, as on {} here",
            app.active_body_name()
        );
        assert_eq!(app.status, on_it);
        drag_to(&mut app, CENTRE);
        release(&mut app);
        assert_eq!(app.status, format!("filled {inside} voxels"), "still \"here\" off the mask");

        let mut app = ringed(1.0);
        press(&mut app, Vector::new(CENTRE.x, CENTRE.y - RING));
        assert!(app.status.starts_with("a fill stops where the mask"), "{}", app.status);
        drag_to(&mut app, CENTRE);
        release(&mut app);
        assert_eq!(app.status, format!("filled {inside} voxels"));

        // The middle is in the colour in hand now, and has nothing to say:
        // what was said of the mask goes all the same.
        press(&mut app, Vector::new(CENTRE.x, CENTRE.y - RING));
        assert!(app.status.starts_with("a fill stops where the mask"), "{}", app.status);
        drag_to(&mut app, CENTRE);
        release(&mut app);
        assert_eq!(app.status, "", "still \"here\" off the mask");

        // Another's words, come in the middle of the drag, are left.
        press(&mut app, Vector::new(CENTRE.x, CENTRE.y - RING));
        app.status = Status::told("another's words");
        drag_to(&mut app, CENTRE);
        release(&mut app);
        assert_eq!(app.status, "another's words");

        press(&mut app, Vector::new(CENTRE.x, CENTRE.y - RING));
        release(&mut app);
        assert!(app.status.starts_with("a fill stops where the mask"), "{}", app.status);
    }

    /// Issue 527. The brush says a mask stops it where it is whole, and is
    /// silent where it is half, for it lays a share there; a Fill says its
    /// own rule at both. Neither says the other's.
    #[test]
    fn a_brush_and_a_fill_on_the_mask_each_say_their_own_rule() {
        for (protection, brush_says) in [(128, false), (255, true)] {
            for fill in [false, true] {
                let mut app = app_on_a_small_ball();
                let volume = app.doc.active_volume_mut();
                let (low, high) = volume.world_bounds().unwrap();
                let (lo, hi) = volume.voxel_bounds(low, high);
                volume.edit_mask(lo, hi, |_, _, _| protection);
                let touch = if fill { PaintTouch::Fill } else { PaintTouch::Loaded };
                update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(touch)));
                app.status = Status::default();
                press(&mut app, CENTRE);
                release(&mut app);
                let brush = app.status.contains("wholly masked here, so the brush does nothing");
                let filled = app.status.contains("a fill stops where the mask is half or more");
                assert_eq!((brush, filled), (brush_says && !fill, fill), "{}", app.status);
            }
        }
    }

    /// A drag of a Fill fills a place once: at half opacity, moved about
    /// inside what it filled, it leaves what one click does. Before, each
    /// event of the pointer poured again.
    #[test]
    fn a_fill_dragged_about_pours_once() {
        let filled = |moves: i32| {
            let mut app = ringed(1.0);
            set(&mut app, PaintingMessage::Opacity(0.5));
            press(&mut app, CENTRE);
            for step in 0..moves {
                drag_to(&mut app, Vector::new(CENTRE.x + 5.0 * step as f32, CENTRE.y));
            }
            release(&mut app);
            (painted(&app), app.status.clone())
        };
        let (once, dragged) = (filled(0), filled(6));
        assert_eq!(once.1, dragged.1);
        assert!(once.0 == dragged.0, "the drag poured more than once");
    }

    /// Issue 527. A Fill dragged from one paint to another fills each once,
    /// whichever it begins on, and leaves what a click on each alone does:
    /// though what it laid on the first is now like the second, and the
    /// second fill would run back into it. The count is of both, once.
    #[test]
    fn a_fill_dragged_over_two_paints_fills_each_once() {
        let (left, right) =
            (Vector::new(CENTRE.x - 40.0, CENTRE.y), Vector::new(CENTRE.x + 40.0, CENTRE.y));
        let two_greys = || {
            let mut app = app_on_a_small_ball();
            app.viewport_size = glam::Vec2::new(SIZE.x, SIZE.y);
            // Divided between the two places the drag goes to, as seen.
            let under = |at: Vector| app.surface_under(glam::Vec2::new(at.x, at.y)).unwrap();
            let (one, other) = (under(left), under(right));
            let volume = app.doc.active_volume_mut();
            let (low, high) = volume.world_bounds().unwrap();
            let (lo, hi) = volume.voxel_bounds(low, high);
            // At half of 100 the 200 becomes about the 150 beside it.
            volume.edit_paint(lo, hi, |_, at, _, _| {
                let grey = if at.distance(one) < at.distance(other) { 200 } else { 150 };
                [grey, grey, grey, 255]
            });
            update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Fill)));
            set(&mut app, PaintingMessage::Colour([100; 3]));
            set(&mut app, PaintingMessage::Opacity(0.5));
            app
        };
        let cells = |app: &Hani| crate::app::test_support::painted_cells(app);
        let bare = cells(&two_greys());
        let [one, other] = [left, right].map(|at| {
            let mut app = two_greys();
            press(&mut app, at);
            release(&mut app);
            cells(&app)
        });
        // What either click changed; none changes what the other does.
        let mut all = 0;
        let mut both = bare.clone();
        for (at, held) in both.iter_mut().enumerate() {
            let changed = [&one, &other].map(|click| click[at] != bare[at]);
            assert_ne!(changed, [true; 2], "the clicks meet at {held:?}");
            if changed.contains(&true) {
                *held = if changed[0] { one[at] } else { other[at] };
                all += 1;
            }
        }
        for (from, to) in [(left, right), (right, left)] {
            let mut app = two_greys();
            press(&mut app, from);
            for at in [CENTRE, to, Vector::new(to.x, to.y + 10.0)] {
                drag_to(&mut app, at);
                update(&mut app, Message::Frame);
            }
            release(&mut app);
            let wrong = cells(&app).iter().zip(&both).filter(|(is, want)| is != want).count();
            assert_eq!(wrong, 0, "{from:?} to {to:?}: {}", app.status);
            assert_eq!(app.status, format!("filled {all} voxels"));
        }
    }

    /// *Coat the body* lays the share the mask leaves free, as every tool
    /// of the core does (`paint/mask_share_tests.rs`, which cannot reach it).
    #[test]
    fn a_coat_of_the_body_lays_the_share_the_mask_leaves_free() {
        let mut app = app_on_a_small_ball();
        let volume = app.doc.active_volume_mut();
        let (low, high) = volume.world_bounds().unwrap();
        let (lo, hi) = volume.voxel_bounds(low, high);
        // Five protections, side by side.
        volume.edit_mask(lo, hi, |_, at, _| [0, 51, 128, 204, 255][(at.x.abs() as usize) % 5]);
        app.coat_the_body_in_colour();
        let volume = app.doc.active_volume();
        let mut seen = std::collections::BTreeSet::new();
        for (cell, rgba) in crate::app::test_support::painted_cells(&app) {
            let protection = volume.mask().at(cell);
            let wanted = laid(
                BARE,
                app.pigment(BrushDirection::Add),
                Holds::Colour,
                hani_core::mask::free(protection),
            );
            assert_eq!(rgba, wanted, "under {protection}");
            seen.insert(protection);
        }
        assert_eq!(seen.into_iter().collect::<Vec<_>>(), [0, 51, 128, 204]);
    }

    /// The colours of a PLY written by the application, read off its header
    /// and its vertex records: 27 bytes each, the last three the colour.
    fn ply_colours(bytes: &[u8]) -> Vec<[u8; 3]> {
        let end = b"end_header\n";
        let body =
            bytes.windows(end.len()).position(|w| w == end).expect("no end_header") + end.len();
        let header = std::str::from_utf8(&bytes[..body]).expect("the header is text");
        let vertices: usize = header
            .lines()
            .find_map(|line| line.strip_prefix("element vertex "))
            .expect("no vertex element")
            .parse()
            .expect("a count");
        (0..vertices)
            .map(|index| {
                let at = body + index * 27 + 24;
                [bytes[at], bytes[at + 1], bytes[at + 2]]
            })
            .collect()
    }

    /// What was painted is in what is exported: a stroke in the colour of
    /// the machine's second filament, written as a PLY, as an OBJ with a
    /// picture, and as a 3MF.
    #[test]
    fn painted_colour_is_in_the_files_that_carry_colour() {
        let directory = Scratch::new("colour-exports");
        let mut app = app();
        let swatch = app.palette.slots[1].colour.swatch().into_rgba8();
        let colour = [swatch[0], swatch[1], swatch[2]];
        let clay = hani_core::paint::layers::CLAY;
        assert_ne!(colour, clay, "the fixture's filament is the clay's colour");
        set(&mut app, PaintingMessage::Colour(colour));
        // Wide, so that the middle of the stroke is all of the colour.
        update(&mut app, Message::Brush(BrushMessage::Falloff(hani_core::FalloffCurve::Wide)));
        stroke(&mut app);

        // A colour for every vertex: the paint, the clay, and the stroke's
        // soft edge between them, which is neither.
        let path = directory.join("painted.ply");
        crate::app::test_support::export_to(&mut app, ExportFormat::Ply, &path);
        assert!(app.status.starts_with("exported"), "{}", app.status);
        let colours = ply_colours(&std::fs::read(&path).expect("the file should be there"));
        // The colour to within a few levels: all of it is only where every
        // voxel round a vertex took all the brush had.
        let near = |one: &[u8], other: [u8; 3]| {
            (0..3).all(|c| (i32::from(one[c]) - i32::from(other[c])).abs() <= 4)
        };
        let painted = colours.iter().filter(|c| near(&c[..], colour)).count();
        let bare = colours.iter().filter(|c| **c == clay).count();
        assert!(painted > 50, "only {painted} vertices of the PLY are the colour painted");
        assert!(bare > painted, "the unpainted ball is not clay: {bare} of {}", colours.len());
        assert!(painted + bare < colours.len(), "the stroke has no soft edge in the file");

        // A picture: texels of the colour, and more of clay.
        let path = directory.join("painted.obj");
        crate::app::test_support::export_to(&mut app, ExportFormat::Textured, &path);
        assert!(app.status.starts_with("exported"), "{}", app.status);
        let picture = image::open(directory.join("painted_1.png"))
            .expect("the picture beside the OBJ")
            .into_rgba8();
        let count =
            |wanted: [u8; 3]| picture.pixels().filter(|pixel| near(&pixel.0[..3], wanted)).count();
        assert!(count(colour) > 300, "only {} texels are the colour painted", count(colour));
        assert!(count(clay) > count(colour));

        // A filament for every triangle: the second, where the stroke is,
        // and no other anywhere.
        let path = directory.join("painted.3mf");
        crate::app::test_support::export_to(&mut app, ExportFormat::ThreeMf, &path);
        assert!(app.status.starts_with("exported"), "{}", app.status);
        let written =
            String::from_utf8_lossy(&std::fs::read(&path).expect("the file should be there"))
                .into_owned();
        // The 3MF's `paint_color` code for each of the first four slots.
        let triangles = |filament: usize| {
            let code = ["4", "8", "0C", "1C"][filament - 1];
            written.matches(&format!("paint_color=\"{code}\"")).count()
        };
        assert!(triangles(2) > 100, "only {} triangles print in the filament", triangles(2));
        for other in [1, 3, 4] {
            assert_eq!(triangles(other), 0, "filament {other} prints something");
        }

        // And a body nobody painted is exported as it always was.
        let mut plain = self::app();
        let path = directory.join("plain.3mf");
        crate::app::test_support::export_to(&mut plain, ExportFormat::ThreeMf, &path);
        let written =
            String::from_utf8_lossy(&std::fs::read(&path).expect("the file should be there"))
                .into_owned();
        assert!(!written.contains("paint_color"), "an unpainted body names a filament");
    }

    /// What arrives from the panel is kept to what the brush can be, and
    /// the panel can be drawn for every state of it.
    #[test]
    fn the_panels_messages_are_kept_in_range_and_every_state_draws() {
        let mut app = app();
        set(&mut app, PaintingMessage::Opacity(7.0));
        assert_eq!(app.painting.opacity, 1.0);
        set(&mut app, PaintingMessage::Opacity(-1.0));
        assert_eq!(app.painting.opacity, OPACITY_SPEC.least());
        set(&mut app, PaintingMessage::Colour([1, 2, 3]));
        set(&mut app, PaintingMessage::Channel(1, 200));
        set(&mut app, PaintingMessage::Channel(9, 77));
        assert_eq!(app.painting.colour, [1, 200, 3]);

        for mode in PaintMode::ALL {
            set(&mut app, PaintingMessage::Mode(mode));
            for touch in PaintTouch::ALL {
                update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(touch)));
                // Every way of painting and every touch drawn as the dock
                // has them, which since issue 270, piece 4 is PAINT IN HAND
                // and TOUCH on the Tool tab (it was PAINT IN HAND on the
                // Library tab), and as the Space card has them.
                drop(app.library(crate::app::Workspace::Paint));
                drop(app.tool_tab(crate::app::Workspace::Paint));
                drop(app.colour_picker(app.takes().weight.number.on.card));
            }
        }
        // The whole window, with the colour brush up.
        drop(app.view());
    }

    /// A wash laid in one stroke out and back beside itself, the way a
    /// painter goes back over a stroke, by pointer moves that come several
    /// to a frame: no voxel of what is seen is lighter after the return
    /// than before it. The maintainer saw a paler seam between the two
    /// passes, 2026-11-25. See `hani_core::paint::stroke`.
    #[test]
    fn going_back_beside_a_wash_never_lightens_it() {
        let mut app = app();
        update(
            &mut app,
            Message::Workspace(WorkspaceMessage::Chosen(crate::app::Workspace::Paint)),
        );
        set(&mut app, PaintingMessage::Colour([220, 220, 220]));
        set(&mut app, PaintingMessage::Coated);
        let wash = app
            .painting
            .rack
            .rack()
            .paints
            .iter()
            .position(|paint| paint.kind == crate::paint_index::Kind::Wash)
            .expect("the starter rack has a wash");
        update(&mut app, Message::Rack(RackMessage::Picked(wash)));
        let seen = |app: &Hani| -> std::collections::HashMap<IVec3, Rgba> {
            let volume = app.doc.active_volume();
            let cells = hani_core::testing::painted_cells(volume, volume.display_paint());
            cells.into_iter().filter(|(_, rgba)| rgba[3] != 0).collect()
        };
        press(&mut app, Vector::new(300.0, 300.0));
        for step in 1..=20 {
            drag_to(&mut app, Vector::new(300.0 + step as f32 * 10.0, 300.0));
            if step % 4 == 0 {
                update(&mut app, Message::Frame);
            }
        }
        update(&mut app, Message::Frame);
        let out = seen(&app);
        for step in 1..=40 {
            drag_to(&mut app, Vector::new(500.0 - step as f32 * 5.0, 315.0));
            if step % 3 == 0 {
                update(&mut app, Message::Frame);
            }
        }
        update(&mut app, Message::Frame);
        let back = seen(&app);
        release(&mut app);
        let lightness = |rgba: Rgba| u32::from(rgba[0]) + u32::from(rgba[1]) + u32::from(rgba[2]);
        let lighter = out
            .iter()
            .filter(|(cell, was)| {
                back.get(*cell).is_some_and(|now| lightness(*now) > lightness(**was))
            })
            .count();
        assert_eq!(lighter, 0, "{lighter} voxels lighter after going back");
        assert!(
            out.iter().any(|(cell, was)| back.get(cell) != Some(was)),
            "going back laid nothing"
        );
    }

    /// What a layer holds at every voxel of the body, bottom layer first:
    /// `held(app, 0)` is the bottom layer's paint, to the byte.
    fn held(app: &Hani, index: usize) -> Vec<(IVec3, Rgba)> {
        let volume = app.doc.active_volume();
        hani_core::testing::painted_cells(volume, volume.layer_fields()[index])
    }

    /// What is seen at `cells`: the stack put together.
    fn seen_at(app: &Hani, cells: &[IVec3]) -> Vec<Rgba> {
        let shown = app.doc.active_volume().display_paint();
        cells.iter().map(|cell| shown.at(*cell)).collect()
    }

    /// The active layer's blend, and how many layers there are.
    fn active(app: &Hani) -> (hani_core::paint::layers::Blend, usize) {
        let layers = app.doc.active_volume().layers();
        (layers.metas()[layers.active()].blend, layers.len())
    }

    /// A stroke, and a frame for the stack to be put together.
    fn stroke_seen(app: &mut Hani) {
        stroke(app);
        update(app, Message::Frame);
    }

    /// The cells the active layer covers fully.
    fn covered(app: &Hani) -> Vec<IVec3> {
        let index = app.doc.active_volume().layers().active();
        held(app, index).into_iter().filter(|(_, rgba)| rgba[3] == 255).map(|(c, _)| c).collect()
    }

    /// Glaze, chosen over a body that is painted, makes a Glaze layer over
    /// the paint, and a stroke there tints what is seen of the paint under
    /// it without touching that paint, to the byte. Paint, chosen again,
    /// makes a Normal layer over the glaze, and a stroke there covers.
    /// Each layer change is one step of the undo history. Before
    /// 2026-11-27 a glaze tinted only its own layer's paint and, over a
    /// voxel that layer had none on, laid a coat that covered the paint
    /// under it.
    #[test]
    fn a_glaze_tints_the_layers_under_it_and_paint_covers_it() {
        use hani_core::paint::layers::Blend;
        // Large enough for a stroke to cover a hundred voxels whole.
        let mut app = set_up(crate::app::test_support::with_ball(24.0));
        // Over an empty layer, the layer itself takes the blend and gives
        // it back. Glaze chosen with a contrast's touch in hand is a brush
        // again.
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Contrast)));
        assert_eq!(active(&app), (Blend::Contrast, 1));
        set(&mut app, PaintingMessage::Mode(PaintMode::Glaze));
        assert_eq!(app.catch.kind, PaintTouch::Loaded);
        assert_eq!(active(&app), (Blend::Glaze, 1));
        assert_eq!(app.mode_in_hand(), PaintMode::Glaze);
        set(&mut app, PaintingMessage::Mode(PaintMode::Paint));
        assert_eq!(active(&app), (Blend::Normal, 1));

        set(&mut app, PaintingMessage::Colour([220, 220, 220]));
        set(&mut app, PaintingMessage::Coated);
        let below = held(&app, 0);
        let steps = app.history.stats().undo_entries;

        set(&mut app, PaintingMessage::Mode(PaintMode::Glaze));
        assert_eq!(active(&app), (Blend::Glaze, 2), "no glaze layer over the paint");
        assert_eq!(app.mode_in_hand(), PaintMode::Glaze);
        assert_eq!(app.history.stats().undo_entries, steps + 1, "a new layer is one step");
        set(&mut app, PaintingMessage::Colour([30, 60, 160]));
        stroke_seen(&mut app);
        assert!(held(&app, 0) == below, "the glaze changed the paint under it");
        let glazed = covered(&app);
        assert!(glazed.len() > 100, "the glaze covered {} voxels fully", glazed.len());
        for [r, g, b, a] in seen_at(&app, &glazed) {
            assert_eq!(a, 255, "the paint under the glaze is not seen");
            // Bluer than the grey, and the grey still showing: not the
            // glaze's own colour laid over it.
            assert!(b > r + 20 && r > 30 + 40, "a blue glaze over grey is {:?}", [r, g, b]);
        }

        set(&mut app, PaintingMessage::Mode(PaintMode::Paint));
        assert_eq!(active(&app), (Blend::Normal, 3), "no normal layer over the glaze");
        set(&mut app, PaintingMessage::Colour([200, 30, 20]));
        stroke_seen(&mut app);
        let painted = covered(&app);
        assert!(painted.len() > 100, "{} voxels covered", painted.len());
        let shown = seen_at(&app, &painted);
        assert!(shown.iter().all(|rgba| *rgba == [200, 30, 20, 255]), "paint did not cover");

        // Undo takes back the stroke, the layer, the glaze's stroke and
        // its layer, one step each.
        for layers in [3, 2, 2, 1] {
            update(&mut app, Message::Undo);
            assert_eq!(active(&app).1, layers);
        }
        assert_eq!(active(&app), (Blend::Normal, 1));
    }

    /// After a wash or a contrast, an ordinary touch goes on a Normal layer
    /// and covers. Before 2026-11-27 it went on painting on the wash's or
    /// the contrast's layer, as a film.
    #[test]
    fn an_ordinary_touch_after_a_wash_or_a_contrast_covers() {
        use hani_core::paint::layers::Blend;
        for (touch, blend) in
            [(PaintTouch::Wash, Blend::Wash), (PaintTouch::Contrast, Blend::Contrast)]
        {
            // Large enough for a stroke to cover a hundred voxels whole.
            let mut app = set_up(crate::app::test_support::with_ball(24.0));
            set(&mut app, PaintingMessage::Colour([220, 220, 220]));
            set(&mut app, PaintingMessage::Coated);
            update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(touch)));
            assert_eq!(active(&app), (blend, 2), "{touch:?}");
            set(&mut app, PaintingMessage::Colour([30, 60, 160]));
            stroke_seen(&mut app);
            update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Loaded)));
            assert_eq!(active(&app), (Blend::Normal, 3), "after {touch:?}");
            assert_eq!(app.mode_in_hand(), PaintMode::Paint);
            set(&mut app, PaintingMessage::Colour([200, 30, 20]));
            stroke_seen(&mut app);
            let painted = covered(&app);
            assert!(painted.len() > 100);
            let shown = seen_at(&app, &painted);
            assert!(
                shown.iter().all(|rgba| *rgba == [200, 30, 20, 255]),
                "paint after {touch:?} did not cover"
            );
        }
    }

    /// Erase changes no layer, whatever touch is chosen while it is in
    /// hand, and takes paint off the layer that is active. The way of
    /// painting shown follows a layer chosen by hand.
    #[test]
    fn erase_changes_no_layer_and_the_mode_shown_follows_the_layer() {
        use hani_core::paint::layers::Blend;
        let mut app = app_on_a_small_ball();
        set(&mut app, PaintingMessage::Coated);
        set(&mut app, PaintingMessage::Mode(PaintMode::Glaze));
        stroke_seen(&mut app);
        assert_eq!(active(&app), (Blend::Glaze, 2));

        update(&mut app, Message::Layers(LayersMessage::Chosen(0)));
        assert_eq!(
            app.mode_in_hand(),
            PaintMode::Paint,
            "a Normal layer chosen by hand is not shown as Paint"
        );
        update(&mut app, Message::Layers(LayersMessage::Chosen(1)));
        assert_eq!(
            app.mode_in_hand(),
            PaintMode::Glaze,
            "a Glaze layer chosen by hand is not shown as Glaze"
        );
        update(&mut app, Message::Layers(LayersMessage::Chosen(0)));

        let steps = app.history.stats().undo_entries;
        let under = held(&app, 0);
        set(&mut app, PaintingMessage::Mode(PaintMode::Erase));
        for touch in [PaintTouch::Wash, PaintTouch::Contrast, PaintTouch::Loaded] {
            update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(touch)));
            assert_eq!(active(&app), (Blend::Normal, 2), "Erase with {touch:?} changed the layer");
        }
        assert_eq!(app.mode_in_hand(), PaintMode::Erase);
        assert_eq!(app.history.stats().undo_entries, steps, "Erase put a layer change on");
        let glaze = held(&app, 1);
        stroke_seen(&mut app);
        assert!(held(&app, 1) == glaze, "the eraser took paint off a layer not active");
        let thinned = held(&app, 0).len() < under.len()
            || held(&app, 0).iter().zip(&under).any(|((_, now), (_, was))| now[3] < was[3]);
        assert!(thinned, "the eraser took nothing off the active layer");
    }
}
