// SPDX-License-Identifier: AGPL-3.0-only

//! Brushes that add: a shape set down on the model, a body lent as a
//! shape, a cable.
//!
//! A brush moves the surface that is there. These set something down on it
//! ([`hani_core::solid`]):
//!
//! * **A shape**: a ball, a box, a cylinder, a cone or a ring. Press where
//!   it goes, drag to size it and to turn it.
//! * **A body of the document**, lent as a shape and set down the same
//!   way: an imported mesh is a body, so this is the insert-mesh brush.
//! * **A cable laid along the model**: drag, and a tube follows the
//!   pointer over the surface, as thick as the brush.
//! * **A cable hung between two points**: press at one end, drag to the
//!   other, and it sags between them by as much as it is told to.
//!
//! Each is **baked into** the body in hand, where it is part of that body
//! from then on and a stroke of the Smooth brush blends it in, or left as
//! **a body of its own**, to be moved and turned later and merged or not.
//! Baked in, the invert key takes the shape OUT of the body: a socket, a
//! groove where a cable would run.
//!
//! # A drag is a try, and the last try is what is kept
//!
//! While a shape is being dragged out it is set down again on every move
//! of the pointer, from the body as it was at the press
//! ([`hani_core::solid::Join::set`]), so what is on the screen is always
//! what letting go would leave. A body of its own is shown the same way,
//! as if baked, until the button comes up: then the body in hand is put
//! back exactly as it was and the shape becomes a body.
//!
//! # What `app.rs` holds for this
//!
//! One field, one message arm, a line at the top of the stroke that hands
//! a drag here while one of these is in hand, a line at the release, and
//! a line where a classic brush is chosen, which puts these away.

use crate::ui::Spec;
use glam::{Vec2, Vec3};
use hani_core::solid::{
    self, BuiltInMap, Draped, End, Form, How, Join, Lent, Lift, Mirrored, Placed, Solid, Step,
};
use hani_core::{BrushDirection, NodeId, Volume};
use iced::widget::{button, column, row, text};
use iced::{Element, Length};

use std::collections::HashMap;
use std::sync::Arc;

use super::Hani;
use super::insert_brushes::Group;
use super::maps::{self, MapName, MapOf};
use super::models::{Fineness, Model, Ready};
use super::set_down::{Goes, OnItsWay};
use super::status::Status;
use crate::message::Message;
use crate::theme;

mod fit;
use crate::app::PanelSection;
use fit::{Drape, Fit};

/// How far off the surface a shape's middle may be held, in halves of its
/// size: at -1 it is sunk to its top, at 1 it rests on the surface.
pub(super) const LIFT_SPEC: Spec = Spec::share(-1.0..=1.0).signed();

/// How far a hung cable may sag, as a share of the distance between its
/// ends.
pub(super) const SAG_SPEC: Spec = Spec::share(0.0..=1.0).word(0.0, "none");

/// How soft a join is until it is set, in voxels: one.
///
/// It was 3 voxels, a fillet that could be seen, from stage C9 of the
/// plan. Both the maintainer's reports of the insert brush in Sculpt were
/// of that join doing what had not been asked for: the body round a shape
/// looking "resampled" (pull request 226), and a shape set down beside
/// another drawn toward it, "like the other meshes have a force field.
/// Doesn't even have to touch" (issue 240). A smooth minimum draws
/// together shapes nearer than its width, so it was made nought. A hard
/// join's crease is then drawn with a dark, hairy fringe (issue 251), and
/// the maintainer, on 2026-11-29: "One voxel is fine for smooth". One voxel
/// leaves alone a surface a voxel or more from the other shape (on it the
/// one field is nought and the other a voxel or more, so the two are a
/// voxel apart and the join is hard there) and bridges only gaps under
/// half a voxel. For the brush, the insert brushes that come with the
/// application and a new insert brush. A brush file says a join
/// that is not none (`join:3`), so one that names none has none, and not this.
pub(super) const DEFAULT_BLEND: f32 = 1.0;

/// What the Soft join number says when it is hovered, in PLACE. It was on the
/// context bar too until issue 270, piece 3b.
pub(super) const SOFT_JOIN_TIP: &str = "How far it is rounded where it meets the body; \
     shapes nearer than this are drawn together";

/// What the status line says while a map or a picture stamp is dragged out
/// past the largest it can be set down at, and is held there (issue 277).
pub(super) const AT_ITS_LARGEST: &str = "At its largest: drag back in to make it smaller";

/// The prompt while the model in hand is made ready.
pub(super) const MAKING_READY: &str = "The model is being made ready";

/// The prompt while the model last let go is on its way.
pub(super) const SETTING_DOWN: &str = "The model is being set down";

/// The prompt while a shape placed in Sculpt waits to be joined. It said
/// "move it with the Transform tool", which Sculpt's rail does not have
/// (issue 269).
pub(super) const PLACED: &str = "Placed: the next one, or another brush, joins it";

/// What a release in Transform says that set nothing down (issue 283).
pub(super) const DRAG_FURTHER: &str = "nothing was set down: drag further";
/// What the release of a map says when it left no body though it was held at
/// its largest: no drag is further.
pub(super) const TOO_SLIGHT: &str =
    "nothing was set down: this map is too slight here, even at its largest";

/// ...and of a drag begun beside the model, or a cable's let go of there
/// (issue 336), in Sculpt as in Transform.
pub(super) const OFF_THE_MODEL: &str = "nothing was set down: that is not on the model";

/// ...and of a map none of whose heights is above zero, which only lowers
/// the surface and so adds nothing, however far it is dragged. The invert key does not help: it turns the map inside
/// out, and then it only raises, and takes nothing away.
pub(super) const ONLY_LOWERS: &str = "nothing was set down: this map only lowers the surface";

/// ...and of the same with the invert key held.
pub(super) const TURNED_ONLY_RAISES: &str =
    "nothing was set down: turned inside out, this map only raises the surface";

/// What a brush file's `add:` says for a vector displacement map.
pub(super) const MAP: &str = "Map";

/// What a brush file's `add:` says for an insert brush of the user's own,
/// whose models are its `model:`s. See `app/presets.rs`.
pub(super) const MODELS: &str = "Models";

/// The softest join the slider offers, in voxels: a boolean row's, which
/// is the narrow band. A shape set down in Sculpt is placed and joined as a
/// boolean row (`app/placed.rs`); the 8 voxels the solid's own join allows
/// (`hani_core::solid::MOST_BLEND`) would be clipped by the band there.
/// By quarters of a voxel, since it is the voxel it is counted in.
pub(super) const BLEND_SPEC: Spec =
    Spec::share(0.0..=hani_core::combine::MOST_BLEND_HALVES as f32 * 0.5)
        .step(0.25, 2)
        .word(0.0, "none");

/// How many straight runs a hung cable is made of.
pub(super) const HUNG_RUNS: usize = 24;

/// How far apart the points of a laid cable are, in its own radii: near
/// enough that the runs read as a curve.
pub(super) const LAID_STEP: f32 = 0.6;

/// Whether a laid cable of `radius` whose last point is `last` takes
/// `here` as its next: when it is at least [`LAID_STEP`] of the radius on.
/// Asked by the drag at each move and by a cable along a sketch
/// (`app/sketch_tube.rs`) at each point of its path.
pub(super) fn laid_takes(last: Vec3, here: Vec3, radius: f32) -> bool {
    last.distance(here) >= radius * LAID_STEP
}

/// What is being added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Insert {
    /// One of the shapes that come with the application.
    Shape(Form),
    /// A model kept in the library for an insert brush, lent as a body
    /// is. See `app/models.rs` and `app/insert_brushes.rs`.
    Model(MapName),
    /// An insert brush with no model in it yet: a press sets nothing down.
    Nothing,
    /// A body of the document, lent as a shape.
    Body(NodeId),
    /// A cable laid along the model under the pointer.
    Laid,
    /// A cable hung between two points.
    Hung,
    /// A vector displacement map, stamped: `app/maps.rs`.
    Map(MapOf),
}

impl Insert {
    pub(super) fn is_cable(self) -> bool {
        matches!(self, Insert::Laid | Insert::Hung)
    }
}

/// What a brush that adds is, apart from any document: what a brush on
/// the palette, and a brush file, keep of one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Shape(Form),
    /// A model kept in the library, in hand in an insert brush: the brush
    /// file lists the brush's models (`app/presets.rs`), and which is in
    /// hand is the hand's.
    Model(MapName),
    /// An insert brush with no model in it yet.
    Nothing,
    Laid,
    Hung,
    /// A copy of a body. The body is a document's, so a brush cannot keep
    /// which: this is only ever the brush in hand.
    Body,
    /// A vector displacement map. A brush file names it apart, with
    /// `map:`, so it is not among the kinds a line's `add:` can name
    /// outright ([`Kind::kept`]).
    Map(MapOf),
}

impl Kind {
    /// The kinds a brush file can name.
    pub(super) fn kept() -> impl Iterator<Item = Kind> {
        Form::ALL.into_iter().map(Kind::Shape).chain([Kind::Laid, Kind::Hung])
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Kind::Shape(form) => form.label(),
            Kind::Model(_) | Kind::Nothing => MODELS,
            Kind::Laid => "Cable",
            Kind::Hung => "Hung cable",
            Kind::Body => "Body",
            Kind::Map(_) => MAP,
        }
    }

    fn is_cable(self) -> bool {
        matches!(self, Kind::Laid | Kind::Hung)
    }

    /// Whether this is an insert brush's model in hand, or its lack: what
    /// a brush that holds models holds. See `app/insert_brushes.rs`.
    pub(super) fn is_model(self) -> bool {
        matches!(self, Kind::Shape(_) | Kind::Model(_) | Kind::Nothing)
    }
}

/// A brush that adds, as it is set up. See [`Kind`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Setup {
    pub what: Kind,
    pub separate: bool,
    pub blend: f32,
    pub lift: f32,
    pub start: End,
    pub end: End,
    pub sag: f32,
    /// Which way up it goes on, in the frame the surface gives it. See
    /// `app/insert_turn.rs`.
    pub turn: glam::Quat,
}

impl Setup {
    /// One of `what`, baked in plainly with its middle on the surface.
    pub(super) fn plain(what: Kind) -> Self {
        Self {
            what,
            separate: false,
            blend: 0.0,
            lift: 0.0,
            start: End::Round,
            end: End::Round,
            sag: 0.0,
            turn: glam::Quat::IDENTITY,
        }
    }

    /// This setup with every number in its range, and with the settings
    /// that mean nothing to its kind at nothing: a shape has no ends, and
    /// only a hung cable sags. Two setups that are the same brush are
    /// then equal.
    pub(super) fn settled(mut self) -> Self {
        self.blend = BLEND_SPEC.held(self.blend);
        self.lift = LIFT_SPEC.held(self.lift);
        self.sag = SAG_SPEC.held(self.sag);
        if !self.what.is_cable() {
            self.start = End::Round;
            self.end = End::Round;
        }
        if self.what != Kind::Hung {
            self.sag = 0.0;
        }
        // A map meets the surface where its own displacement comes to
        // nothing, and is draped on it: no join to soften, nothing to
        // hold it off by.
        if matches!(self.what, Kind::Map(_)) {
            self.blend = 0.0;
            self.lift = 0.0;
        }
        // A turn is a shape's or a body's: a cable follows its line, and a
        // map lies in the surface. A turn that is not one is none.
        let length = self.turn.length();
        if self.what.is_cable()
            || matches!(self.what, Kind::Map(_))
            || !length.is_finite()
            || length < 1.0e-3
        {
            self.turn = glam::Quat::IDENTITY;
        } else if (length - 1.0).abs() > 1.0e-4 {
            self.turn = self.turn.normalize();
        }
        self
    }
}

/// One piece of what a gesture has set down: kept so that the same pieces
/// can be built as a body of their own when the button comes up.
#[derive(Debug, Clone, Copy)]
pub(super) enum Piece {
    Placed(Placed),
    Step(Step),
    /// The body lent, set down here: its seat is a ball of the size and
    /// the frame it was set down with.
    Lent(Placed),
    /// A map stamped here. Its own body is read from the stroke and not built
    /// from where the map was, so only a test keeps its seat, at the size it
    /// was held to (`adding/fit.rs`): how it knows what size a drag came to.
    Map {
        #[cfg(test)]
        seat: Placed,
    },
}

/// What the application remembers for the brushes that add.
pub(super) struct AddState {
    /// What is in hand to add, or nothing for an ordinary brush.
    pub what: Option<Insert>,
    /// A body of its own, and not baked into the one in hand.
    pub separate: bool,
    /// How soft the join to the body is, in voxels.
    pub blend: f32,
    /// How far off the surface it is held. See [`LIFT_SPEC`].
    pub lift: f32,
    /// What is at each end of a cable.
    pub start: End,
    pub end: End,
    /// How far a hung cable sags.
    pub sag: f32,
    /// A copy of the body lent, taken when it was chosen, and the box of
    /// its surface. A copy, because the body it is set down on may be the
    /// very one it was lent from. For a model of an insert brush, the
    /// model made ready for the drag (`app/models.rs`).
    pub(super) lent: Option<Arc<Ready>>,
    /// The shape of the map in hand, held here so that no bound on the shapes
    /// kept has it made again in the middle of a drag (`app/maps.rs`).
    shape: Option<(MapOf, Arc<solid::Relief>)>,
    /// The model last let go, until it is in the document.
    pub(super) on_its_way: Option<OnItsWay>,
    /// The insert brush in hand and its models, when what is in hand is
    /// one of them or it has none. See `app/insert_brushes.rs`.
    pub(super) group: Option<Group>,
    /// Which model was last in hand in each insert brush, by its name, for
    /// the session: taken up again, it has that one in hand.
    pub(super) hands: HashMap<String, Model>,
    /// The name being typed for the model in hand.
    pub(super) model_name: Option<String>,
    /// The maps that have been taken in, for the panel to list.
    pub maps: Vec<MapName>,
    join: Join,
    /// Where the gesture in progress began: the point on the surface and
    /// the way the surface faces there.
    pub(super) press: Option<(Vec3, Vec3)>,
    /// The last point of a cable being laid.
    last: Option<Vec3>,
    /// What the gesture has set down so far.
    pieces: Vec<Piece>,
    /// Whether the gesture in progress takes its shape out of the body.
    pub(super) cut: bool,
    /// Whether the map being dragged is held at the largest it can be
    /// stamped at, the drag having gone on past it. See `adding/fit.rs`.
    pub(super) held: bool,
    /// Whether the drag in progress was begun beside the model, and joined
    /// nothing there: its release says that nothing was set down.
    beside: bool,
    /// A coarse mesh of what a drag holds, drawn until it is set down. See
    /// `app/insert_preview.rs`.
    pub(super) preview: Vec<[Vec3; 3]>,
    /// What the preview of a cable along a sketch was made from, while one
    /// is drawn. See `app/sketch_tube.rs`.
    pub(super) sketched: Option<super::sketch_tube::Sketched>,
    /// The line of it that was last dropped onto the model.
    pub(super) dropped: std::cell::RefCell<super::sketch_tube::Dropped>,
    /// Which way up a shape or a body goes on, and its picture. See
    /// `app/insert_turn.rs`.
    pub turn: glam::Quat,
    pub(super) view: super::insert_turn::TurnView,
    /// From how much work a cable is joined beside the window: [`LONG_JOIN`],
    /// or a test's.
    pub(super) long_join: u64,
    /// The shapes set down in Sculpt by the insert in hand, the last one
    /// last, kept once they are joined or undone, for an undo or a redo to
    /// have them wait again: `Hani::waiting_shape` says which waits. See
    /// `app/placed.rs`.
    pub(super) placed: Vec<super::placed::Placed>,
}

impl Default for AddState {
    /// Baked in with a join of one voxel, half proud of the surface, a cable with
    /// round ends and a little sag: what reads as something set down on
    /// the model and belonging to it.
    fn default() -> Self {
        Self {
            what: None,
            separate: false,
            blend: DEFAULT_BLEND,
            lift: 0.5,
            start: End::Round,
            end: End::Round,
            sag: 0.15,
            lent: None,
            shape: None,
            on_its_way: None,
            group: None,
            hands: HashMap::new(),
            model_name: None,
            maps: Vec::new(),
            join: Join::new(),
            press: None,
            last: None,
            pieces: Vec::new(),
            cut: false,
            held: false,
            beside: false,
            preview: Vec::new(),
            sketched: None,
            dropped: Default::default(),
            long_join: LONG_JOIN,
            placed: Vec::new(),
            turn: glam::Quat::IDENTITY,
            view: super::insert_turn::TurnView::default(),
        }
    }
}

/// How a part goes on, apart from what it is: what PLACE sets. Sculpt and
/// Transform each keep that of their own part (`workspace::Memory`), as
/// each keeps its own brush.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PartSetup {
    blend: f32,
    lift: f32,
    start: End,
    end: End,
    sag: f32,
    turn: glam::Quat,
}

impl Default for PartSetup {
    fn default() -> Self {
        AddState::default().part_setup()
    }
}

impl AddState {
    /// How the part in hand, or the next, goes on.
    pub(super) fn part_setup(&self) -> PartSetup {
        PartSetup {
            blend: self.blend,
            lift: self.lift,
            start: self.start,
            end: self.end,
            sag: self.sag,
            turn: self.turn,
        }
    }

    /// Take `setup` up in place of the one there is.
    pub(super) fn set_part_setup(&mut self, setup: PartSetup) {
        let PartSetup { blend, lift, start, end, sag, turn } = setup;
        (self.blend, self.lift, self.sag, self.turn) = (blend, lift, sag, turn);
        (self.start, self.end) = (start, end);
    }

    /// Back to an ordinary brush.
    pub(super) fn put_away(&mut self) {
        self.what = None;
        self.lent = None;
        self.shape = None;
        self.view.let_the_picture_go();
    }

    /// The shape of `map`, held from now on while it is in hand.
    pub(super) fn shape_of(&mut self, map: MapOf) -> Result<Arc<solid::Relief>, String> {
        if let Some((of, shape)) = &self.shape
            && *of == map
        {
            return Ok(shape.clone());
        }
        let shape = maps::take_up(map)?;
        self.shape = Some((map, shape.clone()));
        Ok(shape)
    }

    /// Let the shape in hand go: the library is read again, and its name may
    /// find another file.
    pub(super) fn forget_the_shape(&mut self) {
        self.shape = None;
    }

    /// The body lent as a shape, and the box of its surface.
    pub(super) fn lent(&self) -> Option<(&Volume, (Vec3, Vec3))> {
        self.lent.as_ref().map(|ready| (&ready.volume, ready.extent))
    }

    /// What is in hand to add, as a brush keeps it.
    pub(super) fn setup(&self) -> Option<Setup> {
        let what = match self.what? {
            Insert::Shape(form) => Kind::Shape(form),
            Insert::Model(name) => Kind::Model(name),
            Insert::Nothing => Kind::Nothing,
            Insert::Body(_) => Kind::Body,
            Insert::Laid => Kind::Laid,
            Insert::Hung => Kind::Hung,
            Insert::Map(map) => Kind::Map(map),
        };
        Some(
            Setup {
                what,
                separate: self.separate,
                blend: self.blend,
                lift: self.lift,
                start: self.start,
                end: self.end,
                sag: self.sag,
                turn: self.turn,
            }
            .settled(),
        )
    }

    /// How what is in hand is turned in the frame the surface gives it:
    /// the turn in hand, and for a model of an insert brush that turn from
    /// the model standing on its own up (`models::STANDING`).
    pub(super) fn standing(&self) -> glam::Quat {
        match self.what {
            Some(Insert::Model(_)) => self.turn * super::models::STANDING,
            _ => self.turn,
        }
    }

    /// Whether what is set down takes away, where the invert key asks for it:
    /// a body of its own takes nothing away, whatever is held.
    fn takes_away(&self, asked: bool) -> bool {
        asked && !self.separate
    }

    pub(super) fn how(&self) -> How {
        How { cut: self.takes_away(self.cut), blend: self.blend }
    }
}

/// Why a drag set nothing down that would have set something down larger: by
/// itself, or `held` to what the memory has room for.
pub(super) fn too_small(held: bool) -> &'static str {
    if held { TOO_SLIGHT } else { DRAG_FURTHER }
}

/// From how much work ([`Join::work_of`]) a cable is joined beside the window
/// and not in the press: about 80 ms of it at the 8 ns a voxel measured
/// on 4 threads (`docs/PERFORMANCE.md`, issue 586), which with the remesh and
/// the entry after it is the 100 ms a press may take.
const LONG_JOIN: u64 = 10_000_000;

/// Where the mirrors of the pieces come in their order, which under a mask in
/// grades tells in what is laid.
#[derive(Clone, Copy)]
pub(super) enum Mirrors {
    /// After all the pieces: a body of its own.
    Last,
    /// Each piece's after it: joined to the body in hand, as a drag does.
    WithEach,
}

/// The pieces of a gesture, and their mirrors where `mirrors` has them, as
/// solids.
pub(super) fn with_solids<R>(
    pieces: &[Piece],
    source: Option<&Ready>,
    flips: &[hani_core::Flip],
    mirrors: Mirrors,
    then: impl FnOnce(&[&dyn Solid]) -> R,
) -> R {
    let lent: Vec<Lent<'_>> = pieces
        .iter()
        .filter_map(|piece| match (piece, source) {
            (Piece::Lent(seat), Some(source)) => Lent::on(
                &source.volume,
                source.extent,
                seat.centre,
                seat.frame.z_axis,
                seat.frame.y_axis,
                seat.half,
                0.0,
            ),
            _ => None,
        })
        .collect();
    let mut solids: Vec<&dyn Solid> = Vec::with_capacity(pieces.len());
    for piece in pieces {
        match piece {
            Piece::Placed(placed) => solids.push(placed),
            Piece::Step(step) => solids.push(step),
            Piece::Lent(_) | Piece::Map { .. } => {}
        }
    }
    solids.extend(lent.iter().map(|lent| lent as &dyn Solid));
    let twins: Vec<Mirrored<'_>> = solids
        .iter()
        .flat_map(|solid| flips.iter().map(|flip| Mirrored::new(*solid, *flip)))
        .collect();
    let twin = |twin| twin as &dyn Solid;
    let all: Vec<&dyn Solid> = match mirrors {
        Mirrors::Last => solids.iter().copied().chain(twins.iter().map(twin)).collect(),
        Mirrors::WithEach => (solids.iter().enumerate())
            .flat_map(|(at, solid)| {
                let its = &twins[at * flips.len()..(at + 1) * flips.len()];
                std::iter::once(*solid).chain(its.iter().map(twin))
            })
            .collect(),
    };
    then(&all)
}

/// The maps a brush that adds can stamp. See `app/maps.rs`.
#[derive(Debug, Clone, PartialEq)]
pub enum MapsMessage {
    /// Ask for a map file to take in.
    Requested,
    /// The file was read and kept, or why not, or the dialog was
    /// dismissed.
    Taken(Option<Result<crate::app::MapName, String>>),
}

/// The controls of the brushes that add.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AddMessage {
    /// Take up something to add (a shape, a body lent as one, a cable), or
    /// with `None` go back to an ordinary brush.
    Chosen(Option<crate::app::Insert>),
    /// Leave what is added as a body of its own, or bake it into the body
    /// in hand.
    SeparateToggled(bool),
    /// How soft the join to the body is, in voxels.
    BlendChanged(f32),
    /// How far off the surface it is held.
    LiftChanged(f32),
    /// What is at the start of a cable, and at its end.
    StartChosen(hani_core::solid::End),
    EndChosen(hani_core::solid::End),
    /// How far a hung cable sags, as a share of its span.
    SagChanged(f32),
}

impl Hani {
    /// Take up a brush that adds, as a brush on the palette has it set up.
    /// The settings that mean nothing to its kind are left as they are in
    /// hand, for the next kind that does use them.
    pub(super) fn take_up(&mut self, setup: Setup) {
        let what = match setup.what {
            Kind::Shape(form) => Insert::Shape(form),
            Kind::Model(name) => Insert::Model(name),
            Kind::Nothing => Insert::Nothing,
            Kind::Laid => Insert::Laid,
            Kind::Hung => Insert::Hung,
            Kind::Map(map) => Insert::Map(map),
            // Which body is not something a brush knows.
            Kind::Body => return,
        };
        self.add_changed(AddMessage::Chosen(Some(what)));
        let state = &mut self.inserts;
        (state.separate, state.blend, state.lift) = (setup.separate, setup.blend, setup.lift);
        // Baked in or a body of its own is the mode's to say: see
        // `app/workspace.rs`.
        state.separate = self.desk.now == crate::app::Workspace::Transform;
        if setup.what.is_cable() {
            (state.start, state.end) = (setup.start, setup.end);
        }
        if setup.what == Kind::Hung {
            state.sag = setup.sag;
        }
        // Which way up it goes on. See `app/insert_turn.rs`.
        state.turn = setup.turn;
        self.refresh_turn_picture();
    }

    /// Whether a drag on the model adds something and is not a stroke.
    pub(super) fn inserting(&self) -> bool {
        self.inserts.what.is_some()
    }

    pub(super) fn add_changed(&mut self, message: AddMessage) {
        let room = self.read_room();
        let asking = self.asking();
        let state = &mut self.inserts;
        match message {
            AddMessage::Chosen(None) => {
                self.put_the_part_away();
            }
            AddMessage::Chosen(Some(what)) => {
                let had = state.what.is_some();
                // Nothing of what is in hand is changed until nothing more
                // can be refused: a refusal leaves it as it was.
                let mut lent = None;
                if let Insert::Body(id) = what {
                    // The copy and the box are found once, here, and not on
                    // every move of the pointer.
                    let Some(source) = self.doc.volume(id) else {
                        self.status = Status::refused("that body is not in the document any more");
                        return;
                    };
                    let Some(ready) = Ready::of(source.duplicated(glam::IVec3::ZERO), false) else {
                        self.status = Status::refused("that body has nothing in it to lend");
                        return;
                    };
                    lent = Some(Arc::new(ready));
                }
                // A model of an insert brush is made ready the first time
                // it is taken up, from its exemplar, and one that cannot be
                // is not taken up. See `app/models.rs`. Beside the window,
                // where there are threads: it is in hand meanwhile, and put
                // away if it cannot be. See `app/making.rs`.
                if let Insert::Model(name) = what {
                    if self.makings.beside {
                        lent = super::models::held(name, &asking);
                    } else {
                        match super::models::ready(name, Fineness::Preview, room) {
                            Ok(ready) => lent = Some(ready),
                            Err(why) => {
                                self.status = Status::refused(format!("{}: {why}", name.as_str()));
                                return;
                            }
                        }
                    }
                }
                // A map is made a shape the first time it is taken up,
                // and one that cannot be is not taken up.
                if let Insert::Map(map) = what
                    && let Err(why) = state.shape_of(map)
                {
                    self.status = Status::refused(why);
                    return;
                }
                // One that is not ready yet itself is nothing to go back to.
                if state.waits_for().is_none() {
                    self.makings.before = state.what;
                }
                state.lent = lent;
                if !matches!(what, Insert::Map(_)) {
                    state.shape = None;
                }
                // The insert brush it is one of. See `app/insert_brushes.rs`.
                state.hold_group_for(what);
                state.what = Some(what);
                // The next press is the part's, and not a point of a
                // measurement.
                self.measure_changed(crate::app::MeasureMessage::Armed(false));
                let state = &mut self.inserts;
                // Baked in in Sculpt, a body of its own in Transform: the
                // mode says, whichever way it was chosen.
                state.separate = self.desk.now == crate::app::Workspace::Transform;
                // A part is over the brush and does not change it: the
                // brush is held under it, whole, for when it is put away
                // (`app/brush_in_hand.rs`). Then one thing in hand at a
                // time: the stamp and a brush's own amounts are put away,
                // as they put each other away.
                if !had {
                    self.hold_the_brush_under();
                }
                self.studio.put_away();
                self.leave_it_to_the_prompt();
            }
            AddMessage::SeparateToggled(separate) => state.separate = separate,
            AddMessage::BlendChanged(voxels) => {
                state.blend = BLEND_SPEC.held(voxels);
            }
            AddMessage::LiftChanged(lift) => {
                state.lift = LIFT_SPEC.held(lift);
            }
            AddMessage::StartChosen(end) => state.start = end,
            AddMessage::EndChosen(end) => state.end = end,
            AddMessage::SagChanged(sag) => {
                state.sag = SAG_SPEC.held(sag);
            }
        }
        // The picture of which way up it goes on. See `app/insert_turn.rs`.
        self.refresh_turn_picture();
    }

    /// The model under the pointer, lifted off it for a cable: the point
    /// its middle runs through, which at a lift of 1 rests the cable on
    /// the surface.
    ///
    /// **The model as it was before the stroke**, along the pointer's own
    /// ray, and facing the way that faced. The pointer's ray lands on the
    /// cable that has just been laid, and a cable whose next point is on
    /// top of its last climbs toward the eye: seen on a screen, where one
    /// drag across the ball filled the view. Nothing when the ray does not
    /// meet the model as it was within a few of the cable's own widths,
    /// which is a pointer over the cable where it overhangs the model's
    /// edge.
    pub(super) fn cable_point(&self, pixel: Vec2) -> Option<Vec3> {
        let landed = self.surface_under(pixel)?;
        let radius = self.brush.radius;
        let point = self.before_under(pixel, landed, radius * 6.0)?;
        let normal = self.doc.active_volume().gradient_world_before(point);
        Some(point + normal * (radius * self.inserts.lift))
    }

    /// One pointer event of a drag that adds. See the module
    /// documentation.
    pub(super) fn add_to(&mut self, pixel: Vec2, direction: BrushDirection, start: bool) {
        let Some(what) = self.inserts.what else {
            return;
        };
        // An insert brush with nothing in it has nothing to set down.
        if what == Insert::Nothing {
            if start {
                self.status = Status::refused("add a model to this insert brush first");
            }
            return;
        }
        // Nor has a model that is not made ready, as the prompt says. And one
        // that could not be set down at the release, because another long work
        // is under way, is not dragged out to be lost.
        if let Insert::Model(_) = what {
            let waits = self.inserts.waits_for().is_some();
            if waits || start && self.still_at_long_work() {
                self.inserts.press = None;
                return;
            }
        }
        if start {
            // The shape placed by the last drag is done: joined now. See
            // `app/placed.rs`.
            let waited = self.rows_placed();
            self.finish_placed();
            self.inserts.press = None;
            self.inserts.last = None;
            self.inserts.pieces.clear();
            self.inserts.held = false;
            self.inserts.beside = false;
            self.inserts.cut = direction == BrushDirection::Subtract;
            let Some(point) = self.surface_under(pixel) else {
                // A press beside the model is how a shape placed is joined
                // with nothing after it, and that is what is said then.
                self.inserts.beside = self.rows_placed() == waited;
                return;
            };
            let normal = self.doc.active_volume().gradient_world(point);
            self.arm_recorder();
            self.inserts.join.begin();
            self.inserts.press = Some((point, normal));
            if what.is_cable() {
                self.inserts.last = self.cable_point(pixel);
            }
            return;
        }
        let Some((centre, normal)) = self.inserts.press else {
            return;
        };
        // **What is set down whole is set down once a frame.** A shape, a
        // body, a map and a hung cable are each put back and joined again
        // from where the press was and where the pointer is now, and nothing
        // of where it was on the way. So of several moves handled together
        // only the last is worth the work: with a mouse that reports eight
        // times a frame the other seven were each a whole join, thrown away
        // by the next. A cable laid along the model is the other kind, made
        // of every point the pointer passed, and takes every move. See
        // `Hani::pointer_in`.
        if self.batching && !matches!(what, Insert::Laid) {
            return;
        }
        if !matches!(what, Insert::Laid) {
            self.phases.count(|frame| frame.redone += 1);
        }
        match what {
            Insert::Shape(_) | Insert::Body(_) | Insert::Map(_) | Insert::Model(_) => {
                // How far the pointer has gone from the press, in the plane
                // of the surface there: as the stamp is sized.
                let (origin, ray) = self.ray_through(pixel);
                let facing = ray.dot(normal);
                if facing.abs() < 1.0e-3 {
                    return;
                }
                let drag = origin + ray * ((centre - origin).dot(normal) / facing) - centre;
                // No bigger than the largest an insert may be: a drag toward
                // the horizon of the surface goes on for ever, and so did the
                // memory a shape that size took.
                let size = drag.length().min(self.largest_insert_mm());
                // Turned in the frame the surface gives it, which way up the
                // panel says. See `app/insert_turn.rs`. A model of an insert
                // brush stands on its own up. See `app/models.rs`.
                let turn = self.inserts.standing();
                let turned = |seat: Placed| Placed {
                    frame: super::insert_turn::turned(seat.frame, turn),
                    ..seat
                };
                let seat = match what {
                    Insert::Shape(form) => {
                        Placed::on(form, centre, normal, drag, size, self.inserts.lift).map(turned)
                    }
                    // A map's square is in the plane of the surface at
                    // the press, and what it is draped on is measured
                    // from there.
                    Insert::Map(_) => Placed::on(Form::Ball, centre, normal, drag, size, 0.0),
                    _ => Placed::on(Form::Ball, centre, normal, drag, size, self.inserts.lift)
                        .map(turned),
                };
                self.inserts.pieces.clear();
                if let Insert::Map(map) = what {
                    // Stamped again where the gesture now has it, and held
                    // at the largest that can be.
                    self.set_map(map, seat);
                    return;
                }
                if let Some(seat) = seat {
                    self.inserts.pieces.push(match what {
                        Insert::Shape(_) => Piece::Placed(seat),
                        _ => Piece::Lent(seat),
                    });
                }
                // Drawn coarse, and set down once, on release. See
                // `app/insert_preview.rs`.
                self.preview_pieces();
            }
            Insert::Hung => {
                let (Some(from), Some(to)) = (self.inserts.last, self.cable_point(pixel)) else {
                    return;
                };
                let points = solid::hang(from, to, self.inserts.sag, -Vec3::Y, HUNG_RUNS);
                self.inserts.pieces = self.cable_pieces(&points, false);
                self.preview_cable(&points, false);
            }
            Insert::Laid => {
                let (Some(last), Some(here)) = (self.inserts.last, self.cable_point(pixel)) else {
                    return;
                };
                let radius = self.brush.radius;
                if !laid_takes(last, here, radius) {
                    return;
                }
                let first = self.inserts.pieces.is_empty();
                let run = Piece::Step(Step { from: last, to: here, radius });
                self.inserts.pieces.push(run);
                self.add_pieces(&[run]);
                if first && let Some(end) = self.inserts.start.piece(last, last - here, radius) {
                    self.inserts.pieces.push(Piece::Placed(end));
                    self.add_pieces(&[Piece::Placed(end)]);
                }
                self.inserts.last = Some(here);
                self.remesh_dirty();
            }
            // Said and returned from above.
            Insert::Nothing => {}
        }
    }

    /// Join `pieces`, each and then its mirrors, to the body in hand.
    fn add_pieces(&mut self, pieces: &[Piece]) {
        let how = self.inserts.how();
        let twins = self.framed_symmetry().twins(super::MIRROR_CENTRE);
        let join = &mut self.inserts.join;
        // Through the door: a Smooth held over the field is finished first.
        // See `hani_core::brush::door`.
        let mut field = self.brush_scratch.settle(self.doc.active_volume_mut());
        with_solids(pieces, None, twins.copies(), Mirrors::WithEach, |solids| {
            join.add_all(&mut field, solids, how)
        });
    }

    /// Draw what the gesture holds, coarse, without touching the body. See
    /// `app/insert_preview.rs`.
    fn preview_pieces(&mut self) {
        let twins = self.framed_symmetry().twins(super::MIRROR_CENTRE);
        let AddState { lent, pieces, preview, .. } = &mut self.inserts;
        *preview = with_solids(pieces, lent.as_deref(), twins.copies(), Mirrors::Last, |solids| {
            super::insert_preview::coarse_mesh(solids)
        });
        self.refresh_overlay();
    }

    /// What is at the ends of a cable through `points`, each facing away
    /// from the cable it is the end of: nothing for a round end, and
    /// nothing for a loop, which has no ends.
    fn cable_ends(&self, points: &[Vec3], closed: bool) -> Vec<Placed> {
        let count = points.len();
        if closed || count < 2 {
            return Vec::new();
        }
        let radius = self.brush.radius;
        let (first, last) = (points[0], points[count - 1]);
        [
            self.inserts.start.piece(first, first - points[1], radius),
            self.inserts.end.piece(last, last - points[count - 2], radius),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// The pieces of a cable of the brush's radius through `points`: a
    /// step from each point to the next, and from the last back to the
    /// first when `closed`, and then its ends.
    fn cable_pieces(&self, points: &[Vec3], closed: bool) -> Vec<Piece> {
        let radius = self.brush.radius;
        let step = |from: Vec3, to: Vec3| Piece::Step(Step { from, to, radius });
        let mut pieces: Vec<Piece> = points.windows(2).map(|run| step(run[0], run[1])).collect();
        if closed && let [first, _, _, ..] = points {
            pieces.push(step(points[points.len() - 1], *first));
        }
        pieces.extend(self.cable_ends(points, closed).into_iter().map(Piece::Placed));
        pieces
    }

    /// Draw a cable of the brush's radius through `points`, and its
    /// mirrors, without touching the body: the surface of the very pieces
    /// that are set down, and, added to the body in hand, its soft join.
    /// See `app/insert_preview.rs`.
    pub(super) fn preview_cable(&mut self, points: &[Vec3], closed: bool) {
        use super::insert_preview::{
            Onto, cable_cell, carried_cell, copied, straightened, surface_of, too_many_copies,
        };
        let radius = self.brush.radius;
        // To a fiftieth of the radius, which is not to be seen.
        let pieces = self.cable_pieces(&straightened(points, radius * 0.02), closed);
        let twins = self.framed_symmetry().twins(super::MIRROR_CENTRE);
        let long: f32 = points.windows(2).map(|run| run[0].distance(run[1])).sum();
        let all = long * (twins.copies().len() + 1) as f32;
        // Many copies of a long thin cable are too much to mesh each where it
        // is at every move. One is meshed and the others are drawn from it,
        // without the join, which is not the same at each.
        let repeated = !twins.copies().is_empty() && too_many_copies(radius, all);
        let cell = if repeated { carried_cell(radius, long, all) } else { cable_cell(radius, all) };
        // A body of its own joins nothing, and what a cut takes is the
        // cable's own shape inside the body.
        let joins = !self.inserts.separate && !self.preview_cuts() && !repeated;
        let onto =
            joins.then(|| Onto { body: self.doc.active_volume(), blend: self.inserts.blend });
        let drawn = |flips: &[hani_core::brush::Flip]| {
            with_solids(&pieces, None, flips, Mirrors::Last, |solids| {
                surface_of(solids, cell, onto)
            })
        };
        self.inserts.preview =
            if repeated { copied(drawn(&[]), twins.copies()) } else { drawn(twins.copies()) };
        self.refresh_overlay();
    }

    /// Whether what is drawn now takes away: a drag's as it was begun, and
    /// one along a sketch by the invert key as it would be at Apply.
    pub(super) fn preview_cuts(&self) -> bool {
        self.inserts.takes_away(if self.inserts.press.is_some() {
            self.inserts.cut
        } else {
            self.stroke_direction() == BrushDirection::Subtract
        })
    }

    /// Whether joining `pieces` and their mirrors is too long to wait for in
    /// the press.
    fn is_long_to_join(&self, pieces: &[Piece]) -> bool {
        let twins = self.framed_symmetry().twins(super::MIRROR_CENTRE);
        // A body of its own is joined to nothing, and a hung cable is one
        // until it is done (`app/placed.rs`).
        let alone = self.inserts.separate || self.inserts.what == Some(Insert::Hung);
        let how = if alone { How::ADD } else { self.inserts.how() };
        let work = with_solids(pieces, None, twins.copies(), Mirrors::WithEach, |solids| {
            Join::work_of(self.doc.active_volume(), solids, how)
        });
        work >= self.inserts.long_join
    }

    /// A cable in hand set down along `points` at once, as a drag that
    /// passed through them would set it down, and as one undo entry: laid,
    /// joined into the body in hand and its stroke finished; hung, placed
    /// (`app/placed.rs`); as a body of its own, made one. A long one is made
    /// beside the window (`app/set_down.rs`), and its tube drawn until it is
    /// there. `direction` is the invert key's, as at a press. See
    /// `app/sketch_tube.rs`.
    ///
    /// Whether it was taken: a long one is refused while another long work
    /// runs, and nothing is changed.
    pub(super) fn lay_cable(
        &mut self,
        points: &[Vec3],
        closed: bool,
        direction: BrushDirection,
    ) -> bool {
        let Some(what) = self.inserts.what.filter(|what| what.is_cable()) else {
            return true;
        };
        let cuts = direction == BrushDirection::Subtract;
        let cut = std::mem::replace(&mut self.inserts.cut, cuts);
        let pieces = self.cable_pieces(points, closed);
        let long = self.is_long_to_join(&pieces);
        if long && self.still_at_long_work() {
            self.inserts.cut = cut;
            return false;
        }
        // The shape placed by the last drag is done: joined now, as at a
        // press.
        self.finish_placed();
        let state = &mut self.inserts;
        state.press = None;
        state.last = None;
        state.pieces.clear();
        state.held = false;
        // Made again, for the last that was drawn may be of the move before.
        self.inserts.preview.clear();
        if long {
            self.preview_cable(points, closed);
        }
        let shown = std::mem::take(&mut self.inserts.preview);
        // A body of its own is made from the pieces, and nothing shows them in
        // the body in hand meanwhile, as a drag does.
        let joined = what == Insert::Laid && !self.inserts.separate;
        if joined && long {
            self.lay_beside(pieces, shown);
            return true;
        }
        self.arm_recorder();
        self.inserts.join.begin();
        if joined {
            self.add_pieces(&pieces);
            self.remesh_dirty();
        }
        self.inserts.pieces = pieces;
        self.set_down(what, shown);
        self.finish_stroke();
        self.refresh_overlay();
        true
    }

    /// The preview over the model, translucent: the accent to add, red to
    /// take away. A drag's, or a cable's along a sketch, whose invert key
    /// is read as it would be at Apply.
    pub(super) fn add_insert_preview(&self, batch: &mut hani_gpu::OverlayBatch) {
        let mut draw = |shown: &[[Vec3; 3]], cut: bool| {
            let colour = if cut { [0.8, 0.12, 0.08, 0.35] } else { [1.0, 0.2, 0.05, 0.3] };
            for [a, b, c] in shown {
                batch.push_triangle(*a, *b, *c, colour);
            }
        };
        // A model let go and not in the document yet. See `app/set_down.rs`.
        if let Some((shown, cut)) = self.on_its_way() {
            draw(shown, cut);
        }
        if self.inserts.press.is_none() && self.inserts.sketched.is_none() {
            return;
        }
        draw(&self.inserts.preview, self.preview_cuts());
    }

    /// The map `relief` with this seat, to be set down here and in each mirror
    /// that symmetry asks for, at the size that fits (`adding/fit.rs`).
    fn fit<'a>(&'a self, relief: &'a solid::Relief, seat: Placed) -> Fit<'a> {
        let sides = self.framed_symmetry().twins(super::MIRROR_CENTRE);
        Fit {
            relief,
            volume: self.doc.active_volume(),
            sides: sides.iter().copied().collect(),
            turned: self.inserts.cut,
            seat,
        }
    }

    /// Put the body in hand back as it was at the press and stamp the
    /// map where the gesture now has it: its displacement of the
    /// surface, up and down (`hani_core::solid`, `relief.rs`). With
    /// the invert key held at the press, the map turned inside out.
    ///
    /// Held at the largest that can be stamped, which the status line then
    /// says ([`AT_ITS_LARGEST`]). See `adding/fit.rs`.
    fn set_map(&mut self, map: MapOf, seat: Option<Placed>) {
        let Ok(relief) = self.inserts.shape_of(map) else {
            return;
        };
        let (seat, drapes, held) = match seat {
            Some(seat) => {
                // At the largest an insert may be, for the memory there is,
                // no more than at the largest a stamp may be, is a drag
                // further (`add_to` holds it there).
                let at_the_most = seat.half >= self.largest_insert_mm();
                let (seat, drapes, held) = self.fit(&relief, seat).held();
                let held = held || at_the_most;
                // With no size that fits there is nothing to set down.
                ((!drapes.is_empty()).then_some(seat), drapes, held)
            }
            None => (None, Vec::new(), false),
        };
        self.inserts.held = held;
        self.inserts.pieces.extend(seat.map(|_seat| Piece::Map {
            #[cfg(test)]
            seat: _seat,
        }));
        let voxel_size = self.doc.voxel_size();
        let turned = self.inserts.cut;
        let join = &mut self.inserts.join;
        // Through the door, as `add_pieces` is.
        let mut field = self.brush_scratch.settle(self.doc.active_volume_mut());
        let volume: &mut Volume = &mut field;
        join.clear(volume);
        let stamps: Vec<Draped<'_>> = (drapes.iter())
            .filter_map(|Drape { centre, frame, half, heights }| {
                Draped::on(&relief, heights, *centre, *frame, *half, voxel_size, turned)
            })
            .collect();
        // Each was found to fit, so none is refused.
        let stamped = join.stamp_all(volume, &stamps);
        debug_assert!(stamped.is_ok(), "a stamp that fits was refused");
        self.remesh_dirty();
    }

    /// A map was asked for or taken in.
    pub(super) fn maps_changed(&mut self, message: MapsMessage) -> iced::Task<Message> {
        match message {
            MapsMessage::Requested => {
                return iced::Task::perform(maps::pick(self.last_folder.clone()), |taken| {
                    Message::Maps(MapsMessage::Taken(taken))
                });
            }
            MapsMessage::Taken(None) => {}
            MapsMessage::Taken(Some(Err(why))) => {
                self.status = Status::refused(format!("that file cannot be a brush's map: {why}"));
            }
            MapsMessage::Taken(Some(Ok(name))) => {
                if !self.inserts.maps.contains(&name) {
                    self.inserts.maps.push(name);
                    self.inserts.maps.sort_by_key(|name| name.as_str().to_lowercase());
                }
                self.add_changed(AddMessage::Chosen(Some(Insert::Map(MapOf::Named(name)))));
            }
        }
        iced::Task::none()
    }

    /// A drag that adds was ended by something other than its button
    /// coming up (`app/dropped_drag.rs`). Nothing is set down: the body in
    /// hand is put back as it was, its stroke is closed with nothing in it,
    /// and the press and its preview go. Does nothing where no press of an
    /// insert is held, as under a stamp or a smoothing.
    pub(super) fn give_up_the_insert(&mut self) {
        if self.inserts.press.take().is_none() {
            return;
        }
        self.inserts.held = false;
        self.inserts.last = None;
        self.inserts.pieces.clear();
        self.inserts.preview.clear();
        // Through the door, as every write of the field here is.
        self.inserts.join.clear(&mut self.brush_scratch.settle(self.doc.active_volume_mut()));
        drop(self.doc.active_volume_mut().end_stroke());
        self.remesh_dirty();
        self.refresh_overlay();
    }

    /// The button came up on a drag that adds. A laid cable gets its far
    /// end. Baked in, the stroke is then finished as any stroke is, by
    /// the caller. As a body of its own, the body in hand is put back as
    /// it was, its stroke is closed with nothing in it, and what was set
    /// down becomes a body.
    pub(super) fn add_released(&mut self) {
        let Some(what) = self.inserts.what else {
            return;
        };
        if std::mem::take(&mut self.inserts.beside) {
            self.status = Status::refused(OFF_THE_MODEL);
        }
        if self.inserts.press.take().is_none() {
            return;
        }
        // What was previewed is set down now, once. See
        // `app/insert_preview.rs`.
        let mut shown = Vec::new();
        if !self.inserts.preview.is_empty()
            || matches!(what, Insert::Shape(_) | Insert::Body(_) | Insert::Model(_) | Insert::Hung)
        {
            shown = std::mem::take(&mut self.inserts.preview);
            self.refresh_overlay();
        }
        if what == Insert::Laid
            && let Some(Piece::Step(last)) = self
                .inserts
                .pieces
                .iter()
                .rev()
                .find(|piece| matches!(piece, Piece::Step(_)))
                .copied()
            && let Some(end) = self.inserts.end.piece(last.to, last.to - last.from, last.radius)
        {
            self.inserts.pieces.push(Piece::Placed(end));
            self.add_pieces(&[Piece::Placed(end)]);
            self.remesh_dirty();
        }
        self.set_down(what, shown);
        self.inserts.held = false;
    }

    /// What a gesture that adds has set down, once it is whole: baked in,
    /// left for the stroke to finish; placed; or made a body of its own,
    /// with the body in hand put back as it was. `shown` is how the drag had
    /// it drawn.
    fn set_down(&mut self, what: Insert, shown: Vec<[Vec3; 3]>) {
        // In Sculpt a shape, a body or a hung cable is placed: a body of its
        // own in a folder that joins it to the body in hand, to be moved and
        // then joined when done. See `app/placed.rs`.
        let placed = !self.inserts.separate
            && matches!(what, Insert::Shape(_) | Insert::Body(_) | Insert::Model(_) | Insert::Hung);
        // Nothing to set down, wherever it was to go: said, as a map too
        // small to leave a body is below.
        if self.inserts.pieces.is_empty() {
            let off = self.cursor.is_some_and(|at| self.surface_under(at).is_none());
            self.status =
                Status::refused(if off { OFF_THE_MODEL } else { DRAG_FURTHER }.to_string());
        }
        if !self.inserts.separate && !placed {
            return;
        }
        // **A map's body is what its stamp added to the body in hand**, or
        // with the invert key what it took out of it, as the cutter: read
        // from the stroke while the stamp is still in it, and so the very
        // thing the drag showed, in every mirror. It was the map's shape
        // built again on a plate of its own, and the plate came with it
        // (issue 278). See `hani_core::solid`, `lifted.rs`.
        let stamped = match what {
            Insert::Map(_) if self.doc.active_volume().is_recording() => {
                let lift = if self.inserts.cut { Lift::Taken } else { Lift::Added };
                Some(solid::lifted(self.doc.active_volume(), lift))
            }
            _ => None,
        };
        // A map none of whose heights is above zero only lowers the surface,
        // and turned inside out by the invert key only raises it: its body is
        // what it raised, or as the cutter what it took away, and either way
        // there is none however far it is dragged. Said so, where "drag
        // further" would not help. Read from the map's own heights, on the
        // grid its shape is built on, and not from what this drag lifted: a
        // groove with a low lip lifts nothing dragged small and a body
        // dragged larger (the review of pull request 335).
        let only_lowers = match what {
            Insert::Map(map) => {
                self.inserts.shape_of(map).is_ok_and(|relief| relief.span().1 <= 0.0)
            }
            _ => false,
        };
        // A body of its own: nothing of it stays in the body in hand.
        self.inserts.join.clear(&mut self.brush_scratch.settle(self.doc.active_volume_mut()));
        drop(self.doc.active_volume_mut().end_stroke());
        self.remesh_dirty();
        let pieces = std::mem::take(&mut self.inserts.pieces);
        if pieces.is_empty() {
            return;
        }
        if self.has_no_room_for("a body") {
            return;
        }
        let name = match what {
            Insert::Shape(form) => form.label().to_string(),
            Insert::Model(model) => model.as_str().to_string(),
            Insert::Body(_) | Insert::Nothing => "Insert".to_string(),
            Insert::Laid | Insert::Hung => "Cable".to_string(),
            Insert::Map(map) => map.label().to_string(),
        };
        let goes = Goes {
            name: hani_core::name_that_fits(&name).to_string(),
            on: self.doc.active(),
            separate: !placed,
            cut: self.inserts.takes_away(self.inserts.cut),
            blend: self.inserts.blend,
        };
        // A model takes longer than a frame, and a long cable may. See
        // `app/set_down.rs`. A drag's cable is not refused for a work that
        // runs, which its press could not know: it is made now.
        let model = match what {
            Insert::Model(model) => Some(model),
            _ => None,
        };
        let long_cable =
            what.is_cable() && !self.long_work.is_running() && self.is_long_to_join(&pieces);
        if model.is_some() || long_cable {
            self.set_down_beside(model, pieces, shown, goes);
            return;
        }
        let twins = self.framed_symmetry().twins(super::MIRROR_CENTRE);
        let voxel_size = self.doc.voxel_size();
        let source = self.inserts.lent.as_deref();
        let made = stamped.unwrap_or_else(|| {
            with_solids(&pieces, source, twins.copies(), Mirrors::Last, |solids| {
                solid::body(voxel_size, solids)
            })
        });
        if made.world_bounds().is_none() {
            self.status = Status::refused(
                match (only_lowers, self.inserts.cut) {
                    (false, _) => too_small(self.inserts.held),
                    (true, false) => ONLY_LOWERS,
                    (true, true) => TURNED_ONLY_RAISES,
                }
                .to_string(),
            );
            return;
        }
        self.put_down(goes, made, None);
    }

    /// What is in hand to add, for the panel's heading.
    pub(super) fn adding_name(&self) -> Option<String> {
        Some(match self.inserts.what? {
            Insert::Shape(form) => format!("INSERT: {}", form.label().to_uppercase()),
            Insert::Model(name) => format!("INSERT: {}", name.as_str().to_uppercase()),
            Insert::Nothing => "INSERT".to_string(),
            Insert::Body(id) => {
                let name = self.doc.node(id).map_or("a body", |node| node.name.as_str());
                format!("INSERT: {}", name.to_uppercase())
            }
            Insert::Laid => "CABLE".to_string(),
            Insert::Hung => "HUNG CABLE".to_string(),
            Insert::Map(map) => format!("STAMP: {}", map.label().to_uppercase()),
        })
    }

    /// The brushes that add, and the settings of the one in hand.
    /// Transform's library, beyond the palette's brushes that add: a copy
    /// of a body, the maps taken in, and taking one in. See
    /// `app/workspace.rs`. Two blocks that fold (issue 270): A COPY OF A
    /// BODY, while the document has a body, and DISPLACEMENT MAPS.
    pub(super) fn adding_library(&self) -> Vec<super::folds::Panel<'_>> {
        let changed = |message: AddMessage| Message::Add(message);
        let state = &self.inserts;
        // Pressed again, the one in hand is put away.
        let choice = |label: String, what: Insert| {
            let live = state.what == Some(what);
            // A share of the row for each letter, as `ui::segmented` gives:
            // in equal shares, seen on a screen, "Cylinder" ran past its
            // edges.
            let share = label.len() as u16 + 2;
            crate::ui::tip(
                button(text(label).size(theme::LABEL_SIZE).width(Length::Fill).center())
                    .width(Length::FillPortion(share))
                    .padding(theme::PAD_CHOICE)
                    .style(if live { theme::tool_button_active } else { theme::tool_button })
                    .on_press(changed(AddMessage::Chosen((!live).then_some(what)))),
                "Drag it out on the model; press again to put it away",
            )
        };
        let mut panels = Vec::new();
        // The bodies of the document, each to be lent as a shape: two to
        // a row, their names being a user's.
        let bodies: Vec<(NodeId, String)> = self
            .doc
            .nodes()
            .iter()
            .filter(|node| node.is_body())
            .map(|node| (node.id, node.name.clone()))
            .collect();
        if !bodies.is_empty() {
            panels.push(self.section(PanelSection::BodyCopies, || {
                let mut panel = column![].spacing(theme::S1);
                for pair in bodies.chunks(2) {
                    let mut assembled = row![].spacing(theme::S1);
                    for (id, name) in pair {
                        assembled = assembled.push(choice(name.clone(), Insert::Body(*id)));
                    }
                    if pair.len() < 2 {
                        assembled = assembled.push(iced::widget::Space::new().width(Length::Fill));
                    }
                    panel = panel.push(assembled);
                }
                panel.into()
            }));
        }
        panels.push(self.section(PanelSection::Maps, || self.maps_block(choice)));
        panels
    }

    /// The maps: the ones that come with it, three to a row, then the ones
    /// taken in, two to a row, their names being a user's, and taking one
    /// in.
    fn maps_block<'a, C>(&'a self, choice: C) -> Element<'a, Message>
    where
        C: Fn(String, Insert) -> Element<'a, Message>,
    {
        let state = &self.inserts;
        let mut panel = column![BuiltInMap::ALL.into_iter().fold(
            row![].spacing(theme::S1),
            |assembled, kind| {
                assembled.push(choice(kind.label().to_string(), Insert::Map(MapOf::BuiltIn(kind))))
            }
        )]
        .spacing(theme::S1);
        for pair in state.maps.chunks(2) {
            let mut assembled = row![].spacing(theme::S1);
            for name in pair {
                assembled = assembled
                    .push(choice(name.as_str().to_string(), Insert::Map(MapOf::Named(*name))));
            }
            if pair.len() < 2 {
                assembled = assembled.push(iced::widget::Space::new().width(Length::Fill));
            }
            panel = panel.push(assembled);
        }
        panel = panel.push(crate::ui::tip(
            button(text("Take in a map…").size(theme::LABEL_SIZE))
                .width(Length::Fill)
                .style(theme::tool_button)
                .on_press(Message::Maps(MapsMessage::Requested)),
            "Read a picture whose brightness is height, to press into the surface",
        ));
        panel.into()
    }

    /// What a drag does with the insert in hand, for the status bar. See
    /// `app/cards.rs`.
    pub(super) fn insert_prompt(&self) -> Option<&'static str> {
        // Only while a drag would add it: with the cut or the mask in hand,
        // the prompt hid every status line they wrote (seen on the screen,
        // 2026-11-26, a ring cut's refusal unread under it).
        if self.tool != super::Tool::Sculpt {
            return None;
        }
        // Nor while Shift smooths over it: `app/shift_smooths.rs`.
        if self.smooths_over() {
            return None;
        }
        let what = self.inserts.what?;
        // A map dragged out past the largest it can be stamped at, while
        // the drag that holds it there is on.
        let dragging = matches!(self.drag.map(|drag| drag.kind), Some(super::DragKind::Sculpt(..)));
        if self.inserts.held && self.inserts.press.is_some() && dragging {
            return Some(AT_ITS_LARGEST);
        }
        // A press of a model does nothing yet. See `app/making.rs` and
        // `app/set_down.rs`.
        if let Insert::Model(_) = what {
            if self.inserts.waits_for().is_some() {
                return Some(MAKING_READY);
            }
            if self.on_its_way().is_some() {
                return Some(SETTING_DOWN);
            }
        }
        // While a cable is laid, how far it is, which the frame writes.
        if what.is_cable() && self.on_its_way().is_some() {
            return None;
        }
        // A shape placed and not yet joined. See `app/placed.rs`.
        if self.waiting_shape().is_some() && self.inserts.press.is_none() {
            return Some(PLACED);
        }
        Some(self.how_it_goes_on(what))
    }

    /// The gesture that adds `what`: the prompt (issue 591).
    fn how_it_goes_on(&self, what: Insert) -> &'static str {
        // With a shape on the Stroke strip a cable follows the line drawn.
        // See `app/sketch_tube.rs`.
        if what.is_cable() && self.stroke_sketches() {
            return "Draw the line for the cable to follow";
        }
        match (what, self.inserts.separate) {
            (Insert::Laid, _) => "Drag along the model; the brush's radius is its thickness",
            (Insert::Map(_), false) => {
                "Press, drag to size and turn; Ctrl or Alt turns it inside out"
            }
            (Insert::Hung, _) => "Press at one end, drag to the other",
            (Insert::Nothing, _) => "Add a model to this insert brush",
            (_, true) => "Press where it goes, drag to size and turn it",
            (_, false) => "Press, drag to size and turn; Ctrl or Alt takes it out",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::{same_field, solid_voxels};
    use crate::app::{BrushMessage, StudioMessage, TurnMessage, Workspace, WorkspaceMessage};
    use crate::message::{PointerButton, PointerEvent};
    use hani_core::testing::tally;
    use hani_core::{BrushKind, BrushScratch};

    const SIZE: iced::Vector = iced::Vector { x: 800.0, y: 600.0 };

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
        // As if a frame followed: a move waits for one. See `pointer_in`.
        app.handle_moves();
    }

    fn app() -> Hani {
        Hani::with_tablet(crate::tablet::Tablet::inert())
    }

    fn press(app: &mut Hani, at: Vec2) {
        let position = iced::Vector::new(at.x, at.y);
        update(
            app,
            Message::Pointer(PointerEvent::Pressed {
                button: PointerButton::Left,
                position,
                size: SIZE,
            }),
        );
    }

    fn move_to(app: &mut Hani, at: Vec2) {
        let position = iced::Vector::new(at.x, at.y);
        update(app, Message::Pointer(PointerEvent::Moved { position, size: SIZE }));
    }

    /// The release, and the shape it placed taken as done, as the next press
    /// or the insert put away would take it: what every test below written
    /// before shapes were placed checks. The placing itself is tested in
    /// `app/placed.rs`.
    fn release(app: &mut Hani) {
        update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
        app.finish_placed();
    }

    /// A drag from one pixel to another, in a dozen moves.
    fn drag(app: &mut Hani, from: Vec2, to: Vec2) {
        press(app, from);
        for step in 1..=12 {
            move_to(app, from.lerp(to, step as f32 / 12.0));
        }
        release(app);
    }

    fn choose(app: &mut Hani, what: Insert) {
        update(app, Message::Add(AddMessage::Chosen(Some(what))));
    }

    fn set(app: &mut Hani, message: AddMessage) {
        update(app, Message::Add(message));
    }

    const MIDDLE: Vec2 = Vec2::new(400.0, 300.0);

    /// The point of the fresh ball's surface under a pixel, and the way
    /// out from the ball there.
    fn on_the_ball(pixel: Vec2) -> (Vec3, Vec3) {
        let mut looking = app();
        move_to(&mut looking, pixel);
        let point = looking.surface_under(pixel).expect("the ball is under the pixel");
        (point, point.normalize())
    }

    /// Whether a point is inside the active body.
    fn solid_at(app: &Hani, point: Vec3) -> bool {
        app.doc.active_volume().sample_world(point) < 0.0
    }

    /// A shape turned in its picture goes on turned: stood on its +X, a
    /// cylinder's own x is out along the surface's normal, and its axis
    /// lies in the surface. Turned by a drag on the picture, it is turned
    /// about the normal, which the shape's axis follows. See
    /// `app/insert_turn.rs`.
    #[test]
    fn a_shape_goes_on_the_way_up_its_picture_says() {
        let mut app = app();
        choose(&mut app, Insert::Shape(Form::Cylinder));
        assert!(app.inserts.view.picture.is_some(), "a shape in hand has no picture");
        update(&mut app, Message::Turn(TurnMessage::Stood(0)));
        press(&mut app, MIDDLE);
        move_to(&mut app, MIDDLE + Vec2::new(40.0, 0.0));
        let (seat, normal) = match (app.inserts.pieces.first(), app.inserts.press) {
            (Some(Piece::Placed(seat)), Some((_, normal))) => (*seat, normal),
            _ => panic!("a shape is being dragged out"),
        };
        assert!((seat.frame.x_axis - normal).length() < 1.0e-3, "its x is not out of the surface");
        assert!(seat.frame.z_axis.dot(normal).abs() < 1.0e-3, "its axis is not in the surface");
        release(&mut app);

        // A drag across the picture turns it about the normal.
        let before = app.inserts.turn;
        update(&mut app, Message::Turn(TurnMessage::Moved(iced::Point::new(10.0, 50.0))));
        update(&mut app, Message::Turn(TurnMessage::Pressed { look: false }));
        update(&mut app, Message::Turn(TurnMessage::Moved(iced::Point::new(60.0, 50.0))));
        update(&mut app, Message::Turn(TurnMessage::Released));
        let after = app.inserts.turn;
        assert!(before.angle_between(after) > 0.3, "the drag did not turn it");
        assert!(((after * Vec3::X).z - 1.0).abs() < 1.0e-3, "a drag across tipped it");

        // A right drag looks round it and leaves the turn alone.
        update(&mut app, Message::Turn(TurnMessage::Pressed { look: true }));
        update(&mut app, Message::Turn(TurnMessage::Moved(iced::Point::new(120.0, 80.0))));
        update(&mut app, Message::Turn(TurnMessage::Released));
        assert_eq!(app.inserts.turn, after, "looking round it turned it");

        // Kept with a brush, and taken up again.
        let setup = app.inserts.setup().expect("a shape in hand");
        assert_eq!(setup.turn, after);
        update(&mut app, Message::Turn(TurnMessage::Reset));
        assert_eq!(app.inserts.turn, glam::Quat::IDENTITY);
        app.take_up(setup);
        assert_eq!(app.inserts.turn, after, "a brush's turn was not taken up");
    }

    /// A shape dragged out bigger than a copy of the body may hold is set
    /// down all the same. It took the application down: the join copied the
    /// whole of the shape's box, and past 113 voxels from the shape's
    /// middle to its edge that was more than a copy holds, which the core
    /// answers by panicking. At half the voxel size the application opens
    /// with, that is a ball of 14 mm, on a ball of 20.
    #[test]
    fn a_shape_dragged_out_past_any_size_is_set_down() {
        let mut app = app();
        crate::app::test_support::resampled_to(&mut app, super::super::VOXEL_SIZE_MM / 2.0);
        choose(&mut app, Insert::Shape(Form::Ball));
        press(&mut app, MIDDLE);
        for step in 1..=4 {
            move_to(&mut app, MIDDLE + Vec2::new(70.0, 20.0) * step as f32);
        }
        let voxels = match app.inserts.pieces.first() {
            Some(Piece::Placed(seat)) => seat.half / app.doc.voxel_size(),
            _ => panic!("a shape is being dragged out"),
        };
        assert!(voxels > 125.0, "the drag made a ball of only {voxels} voxels");
        let (point, out) = match app.inserts.press {
            Some(press) => press,
            None => panic!("the press found the ball"),
        };
        release(&mut app);
        // Solid a good way out from where the ball's surface was, and one
        // stroke: undone, the ball is as it was.
        let half = voxels * app.doc.voxel_size();
        // Its middle is lifted off the surface by a share of its size.
        let top = half * (app.inserts.lift + 1.0);
        assert!(solid_at(&app, point + out * (top * 0.9)), "nothing was set down");
        assert!(!solid_at(&app, point + out * (top * 1.1)), "what was set down is too big");
        update(&mut app, Message::Undo);
        assert!(!solid_at(&app, point + out * (top * 0.5)), "the shape is still there");
    }

    /// What one move of a drag costs, by the shape's size. A measurement,
    /// run by hand in release: `cargo test --release -p hani-app --
    /// --ignored what_a_move_of_an_insert_costs --nocapture`.
    #[test]
    #[ignore = "a measurement, not a claim: run by hand, in release"]
    fn what_a_move_of_an_insert_costs() {
        for form in [Form::Ball, Form::Box] {
            for pixels in [40.0, 120.0, 240.0] {
                let mut app = app();
                choose(&mut app, Insert::Shape(form));
                press(&mut app, MIDDLE);
                move_to(&mut app, MIDDLE + Vec2::new(pixels * 0.5, 0.0));
                let started = web_time::Instant::now();
                let moves = 6;
                for step in 0..moves {
                    move_to(&mut app, MIDDLE + Vec2::new(pixels + step as f32, 0.0));
                }
                let each = started.elapsed().as_secs_f64() * 1000.0 / moves as f64;
                let half = match app.inserts.pieces.first() {
                    Some(Piece::Placed(seat)) => seat.half / app.doc.voxel_size(),
                    _ => 0.0,
                };
                eprintln!("{form:?} {half:.0} voxels: {each:.1} ms a move");
                release(&mut app);
            }
        }
    }

    /// The engine's account of `moves` moves, a move's worth, for the
    /// measurements below ([`tally::clock`]).
    fn parts_of_a_move(moves: i32) -> String {
        let spent = tally::spent();
        let each = |time: std::time::Duration| time.as_secs_f64() * 1000.0 / f64::from(moves);
        format!(
            "planning {:.1}, copying {:.1}, visiting {:.1}, scanning {:.1}, marking {:.1}",
            each(spent.planning),
            each(spent.copying),
            each(spent.visiting.iter().sum()),
            each(spent.scanning),
            each(spent.marking),
        )
    }

    /// What one move of a drag of a map costs, at 64 voxels across and
    /// dragged far off the model, where it is held at its largest, and what
    /// the release then costs, in Sculpt and in Transform. A measurement,
    /// run by hand in release: `cargo test --release -p hani-app --
    /// --ignored what_a_move_of_a_map_costs --nocapture`.
    #[test]
    #[ignore = "a measurement, not a claim: run by hand, in release"]
    fn what_a_move_of_a_map_costs() {
        for kind in BuiltInMap::ALL {
            for workspace in [Workspace::Sculpt, Workspace::Transform] {
                for far in [false, true] {
                    let mut app = app();
                    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(workspace)));
                    choose(&mut app, Insert::Map(MapOf::BuiltIn(kind)));
                    press(&mut app, MIDDLE);
                    // Far off the model, or as many pixels as come to 32
                    // voxels from the middle to the edge.
                    let mut pixels = if far { 3400.0 } else { 60.0 };
                    for _ in 0..4 {
                        move_to(&mut app, MIDDLE - Vec2::new(pixels, 0.0));
                        if !far {
                            pixels *= 32.0 / map_half(&app);
                        }
                    }
                    tally::clock(true);
                    let started = web_time::Instant::now();
                    let moves = 6;
                    let mut remesh = 0.0;
                    for step in 0..moves {
                        let nudge = if far { step as f32 } else { 0.01 * (step % 2) as f32 };
                        move_to(&mut app, MIDDLE - Vec2::new(pixels + nudge, 0.0));
                        remesh += f64::from(app.perf.remesh_ms) / f64::from(moves);
                    }
                    let each = started.elapsed().as_secs_f64() * 1000.0 / f64::from(moves);
                    let parts = parts_of_a_move(moves);
                    let half = map_half(&app);
                    let held = app.insert_prompt() == Some(AT_ITS_LARGEST);
                    // How much of a move is finding the largest that fits:
                    // the same search again, for the size the drag asks for.
                    let search = {
                        let relief = maps::relief(MapOf::BuiltIn(kind)).expect("a shape");
                        let seat = match app.inserts.pieces.first() {
                            Some(Piece::Map { seat }) => *seat,
                            _ => panic!("a map is being dragged out"),
                        };
                        let asked = if far { app.largest_insert_mm() } else { seat.half };
                        let started = web_time::Instant::now();
                        std::hint::black_box(
                            app.fit(&relief, Placed { half: asked, ..seat }).held(),
                        );
                        started.elapsed().as_secs_f64() * 1000.0
                    };
                    let started = web_time::Instant::now();
                    update(
                        &mut app,
                        Message::Pointer(PointerEvent::Released { button: PointerButton::Left }),
                    );
                    let released = started.elapsed().as_secs_f64() * 1000.0;
                    eprintln!(
                        "{kind:?} in {workspace:?}, {:.0} voxels across{}: {each:.1} ms a move, \
                         {search:.1} ms of it the surface under it and whether it fits, \
                         {parts}, the remesh {remesh:.1}; {released:.1} ms the release",
                        half * 2.0,
                        if held { ", held at its largest" } else { "" },
                    );
                }
            }
        }
    }

    /// A shape being dragged is previewed and the body in hand is not
    /// touched until the button comes up; then it is set down once, and the
    /// preview is gone.
    #[test]
    fn a_shape_is_previewed_while_dragged_and_set_down_on_release() {
        let mut app = app();
        choose(&mut app, Insert::Shape(Form::Box));
        press(&mut app, MIDDLE);
        move_to(&mut app, MIDDLE + Vec2::new(60.0, 0.0));
        assert!(!app.inserts.preview.is_empty());
        assert!(same_field(&app, &self::app()), "a move joined the shape");
        release(&mut app);
        assert!(app.inserts.preview.is_empty(), "the preview outlived the drag");
        assert!(!same_field(&app, &self::app()), "nothing was set down");
        update(&mut app, Message::Undo);
        assert!(same_field(&app, &self::app()), "the set-down was not one undo");
    }

    /// A drag far past the model sets down a shape no bigger than the
    /// largest an insert may be, of every form. Unbounded, a drag of three
    /// thousand pixels asked for a ball hundreds of millimetres across, and
    /// the memory it took down the application: reported by the maintainer.
    ///
    /// What is held is the seat the drag asks for, which is what the
    /// release sets down. The release is not made here: it built five
    /// shapes of the largest size there is, 1.9 GB at the peak and three
    /// quarters of the test's time, after the assertion had passed (issue
    /// 195). One release of a ball alone at that size, by a test of its
    /// own, measured 2.3 s and 1.39 GB at the peak in the dev profile, and
    /// was left out as well: no test sets a shape down at the largest size.
    #[test]
    fn a_drag_far_past_the_model_is_held_to_the_largest_shape() {
        for form in Form::ALL {
            let mut app = app();
            choose(&mut app, Insert::Shape(form));
            press(&mut app, Vec2::new(400.0, 120.0));
            move_to(&mut app, Vec2::new(-3000.0, 300.0));
            let half = match app.inserts.pieces.first() {
                Some(Piece::Placed(seat)) => seat.half,
                _ => panic!("{form:?}: a shape is being dragged out"),
            };
            assert!(
                half <= app.largest_insert_mm() + 1e-3,
                "{form:?} is {half} mm from its middle"
            );
        }
    }

    /// Moves that arrive between two frames set a shape down once, where
    /// the last of them left the pointer, and it is the shape a move a frame
    /// leaves, to the bit.
    #[test]
    fn moves_that_arrive_together_set_a_shape_down_once() {
        let to = MIDDLE + Vec2::new(40.0, 12.0);
        let moved = |step: usize| {
            let at = MIDDLE.lerp(to, step as f32 / 12.0);
            Message::Pointer(PointerEvent::Moved {
                position: iced::Vector::new(at.x, at.y),
                size: SIZE,
            })
        };

        // A frame after every move: the helper handles each as it comes.
        let mut one_a_frame = app();
        choose(&mut one_a_frame, Insert::Shape(Form::Ball));
        press(&mut one_a_frame, MIDDLE);
        one_a_frame.phases.end_frame();
        for step in 1..=12 {
            update(&mut one_a_frame, moved(step));
        }
        assert_eq!(one_a_frame.phases.end_frame().redone, 12);
        release(&mut one_a_frame);

        // Every move, and then the frame.
        let mut together = app();
        choose(&mut together, Insert::Shape(Form::Ball));
        press(&mut together, MIDDLE);
        together.phases.end_frame();
        for step in 1..=12 {
            drop(together.update(moved(step)));
        }
        drop(together.update(Message::Frame));
        let frame = together.phases.last();
        assert_eq!((frame.events, frame.redone), (12, 1), "set down once for twelve moves");
        release(&mut together);

        let (one, other) = (one_a_frame.doc.active_volume(), together.doc.active_volume());
        let (mut differing, mut near) = (0, 0);
        for index in 0..60 * 60 * 60 {
            let cell = glam::IVec3::new(index % 60, index / 60 % 60, index / 3600);
            let point = (cell.as_vec3() - 30.0) * 0.8;
            let (a, b) = (one.sample_world(point), other.sample_world(point));
            differing += usize::from(a.to_bits() != b.to_bits());
            near += usize::from(a.abs() < 2.5);
        }
        assert!(near > 1000, "the points compared miss the surface");
        assert_eq!(differing, 0, "moves handled together set a different shape down");
        assert!(solid_voxels(&together) > solid_voxels(&app()), "nothing was set down");
        assert_eq!(
            together.history.stats().undo_entries,
            one_a_frame.history.stats().undo_entries,
            "one undo either way"
        );
    }

    /// A shape is set down by a drag: where the press was, as big as the
    /// drag is long. Dragged out and back in it is the size it ended at.
    /// The invert key takes it out of the body. It is one undo.
    #[test]
    fn a_shape_is_set_down_by_a_drag() {
        let (point, out) = on_the_ball(MIDDLE);
        let mut app = app();
        choose(&mut app, Insert::Shape(Form::Ball));
        assert!(app.inserting());
        assert_eq!(app.live_brush_name(), "INSERT: BALL");
        assert_eq!(app.status_shown().0, "Press, drag to size and turn; Ctrl or Alt takes it out");
        set(&mut app, AddMessage::LiftChanged(0.0));
        drag(&mut app, MIDDLE, MIDDLE + Vec2::new(40.0, 0.0));
        // How far the pointer went, on the ball: what the ball is across.
        let half = (on_the_ball(MIDDLE + Vec2::new(40.0, 0.0)).0 - point).length();
        assert!(half > 2.0, "the fixture's drag is only {half} mm");
        assert!(solid_at(&app, point + out * (half * 0.8)), "nothing was set down at the press");
        assert!(!solid_at(&app, point + out * (half * 1.3)), "what was set down is too big");
        assert!(app.history.can_undo());

        // Out to twice that and back: the same as never having gone.
        let mut there_and_back = self::app();
        choose(&mut there_and_back, Insert::Shape(Form::Ball));
        set(&mut there_and_back, AddMessage::LiftChanged(0.0));
        press(&mut there_and_back, MIDDLE);
        for far in [20.0, 60.0, 80.0, 60.0, 40.0] {
            move_to(&mut there_and_back, MIDDLE + Vec2::new(far, 0.0));
        }
        release(&mut there_and_back);
        assert!(!solid_at(&there_and_back, point + out * (half * 1.3)), "the bigger try was left");
        assert!(solid_at(&there_and_back, point + out * (half * 0.8)));

        // Two undos: the join, which leaves the shape placed again, and the
        // placing. See `app/placed.rs`.
        update(&mut app, Message::Undo);
        update(&mut app, Message::Undo);
        assert!(same_field(&app, &self::app()), "a shape set down was not undone");
        assert_eq!(app.doc.node_count(), 1, "the placed shape's folder was left");

        // The invert key takes the shape out of the body.
        app.control = true;
        drag(&mut app, MIDDLE, MIDDLE + Vec2::new(40.0, 0.0));
        app.control = false;
        assert!(!solid_at(&app, point - out * (half * 0.6)), "nothing was taken out");
        assert!(solid_at(&app, point - out * (half * 1.4)), "too much was taken out");

        // A press with no drag sets nothing down.
        let mut pressed = self::app();
        choose(&mut pressed, Insert::Shape(Form::Box));
        press(&mut pressed, MIDDLE);
        release(&mut pressed);
        assert!(same_field(&pressed, &self::app()));
    }

    /// A vector displacement map is stamped by a drag, as a shape is set
    /// down: it stands on the model where the press was, it is one undo,
    /// dragging it about leaves no trace, the invert key turns it inside
    /// out and digs what it raised, and as a body of its own the body in
    /// hand is left as it was.
    #[test]
    fn a_map_is_stamped_by_a_drag() {
        let (point, out) = on_the_ball(MIDDLE);
        let horn = Insert::Map(MapOf::BuiltIn(BuiltInMap::Stud));
        let mut app = app();
        choose(&mut app, horn);
        assert!(app.inserting());
        // It is the brush of that name on the palette, and is called it.
        assert_eq!(app.live_brush_name(), "STUD");
        let before = solid_voxels(&app);
        drag(&mut app, MIDDLE, MIDDLE + Vec2::new(60.0, 0.0));
        let half = (on_the_ball(MIDDLE + Vec2::new(60.0, 0.0)).0 - point).length();
        // The stud is 0.63 of the square's half-width high in its middle.
        assert!(solid_at(&app, point + out * (half * 0.5)), "no stud stands at the press");
        assert!(!solid_at(&app, point + out * (half * 0.8)), "what was stamped is too high");
        assert!(solid_voxels(&app) > before);
        assert!(app.history.can_undo());

        let mut there_and_back = self::app();
        choose(&mut there_and_back, horn);
        press(&mut there_and_back, MIDDLE);
        for far in [30.0, 90.0, 60.0] {
            move_to(&mut there_and_back, MIDDLE + Vec2::new(far, 0.0));
        }
        release(&mut there_and_back);
        assert!(same_field(&there_and_back, &app), "a stamp left a trace of where it was dragged");

        update(&mut app, Message::Undo);
        assert!(same_field(&app, &self::app()), "a stamp was not one undo");

        // Turned inside out: a socket the shape of the stud.
        app.control = true;
        drag(&mut app, MIDDLE, MIDDLE + Vec2::new(60.0, 0.0));
        app.control = false;
        assert!(!solid_at(&app, point - out * (half * 0.4)), "nothing was dug");
        assert!(solid_voxels(&app) < before);

        // A body of its own.
        let mut apart = self::app();
        choose(&mut apart, horn);
        set(&mut apart, AddMessage::SeparateToggled(true));
        let bodies = apart.doc.body_count();
        drag(&mut apart, MIDDLE, MIDDLE + Vec2::new(60.0, 0.0));
        assert_eq!(apart.doc.body_count(), bodies + 1);
        assert_eq!(apart.status, "Stud added as a body of its own");
        update(&mut apart, Message::Undo);
        assert!(same_field(&apart, &self::app()));

        // A map that is not there is said, and is not taken up.
        let mut missing = self::app();
        let gone = MapOf::named("no such map anywhere").expect("a name");
        choose(&mut missing, Insert::Map(gone));
        assert!(!missing.inserting());
        assert!(missing.status.contains("no such map anywhere"), "{}", missing.status);
        // A map taken in is in hand, and one that could not be is said.
        let name = MapName::new("Ear").expect("a name");
        let _ = missing.maps_changed(MapsMessage::Taken(Some(Err("not a picture".to_string()))));
        assert!(missing.status.contains("not a picture"));
        let _ = missing.maps_changed(MapsMessage::Taken(Some(Ok(name))));
        assert_eq!(missing.inserts.maps, vec![name]);
    }

    /// How far from its middle the map being dragged reaches, in voxels.
    fn map_half(app: &Hani) -> f32 {
        match app.inserts.pieces.first() {
            Some(Piece::Map { seat }) => seat.half / app.doc.voxel_size(),
            _ => panic!("a map is being dragged out"),
        }
    }

    /// The seat of the map being dragged out.
    fn map_seat(app: &Hani) -> Placed {
        match app.inserts.pieces.first() {
            Some(Piece::Map { seat }) => *seat,
            _ => panic!("a map is being dragged out"),
        }
    }

    /// How many voxels the box of each stamp of the map being dragged out
    /// would be, its own and each mirror's, at `scale` times the size it
    /// has: or nothing where that size is more than is set down.
    fn stamps_at(app: &Hani, kind: BuiltInMap, scale: f32) -> Option<Vec<i64>> {
        let relief = maps::relief(MapOf::BuiltIn(kind)).expect("a shape");
        let seat = map_seat(app);
        let (volume, turned) = (app.doc.active_volume(), app.inserts.cut);
        app.fit(&relief, seat).at(seat.half * scale).map(|drapes| {
            drapes.iter().map(|drape| drape.samples(&relief, volume, turned)).collect()
        })
    }

    /// What is held of a map held at its largest, whatever the body and
    /// the symmetry: its stamps together are no more than one may be,
    /// and a hundredth larger they are more. The second is what says the
    /// size is the LARGEST that fits and not just one that does: with the
    /// search for it cut from twelve halvings to one, the size held is
    /// half of what the drag asks for, and a hundredth more fits.
    fn it_is_the_largest_that_fits(app: &Hani, kind: BuiltInMap, said: &str) -> Vec<i64> {
        assert_eq!(app.insert_prompt(), Some(AT_ITS_LARGEST), "{said}: it is not held");
        let stamps = stamps_at(app, kind, 1.0).expect("what was set down fits");
        let together: i64 = stamps.iter().sum();
        assert!(
            together <= hani_core::region::MAX_SAMPLES,
            "{said}: its stamps are {together} voxels together: {stamps:?}"
        );
        let larger = stamps_at(app, kind, 1.01);
        assert!(
            larger.is_none(),
            "{said}: held at {} voxels, and a hundredth larger fits too: {larger:?}",
            map_half(app)
        );
        stamps
    }

    /// How far from the press the pointer at `pixel` asks for, in voxels,
    /// measured as `add_to` measures it: in the plane of the surface at
    /// the press.
    fn asked_at(app: &Hani, pixel: Vec2) -> f32 {
        let (centre, normal) = app.inserts.press.expect("a press");
        let (origin, ray) = app.ray_through(pixel);
        let drag = origin + ray * ((centre - origin).dot(normal) / ray.dot(normal)) - centre;
        drag.length() / app.doc.voxel_size()
    }

    /// The pixel along the row through `from`, going left, at which the
    /// drag first asks for `voxels` from the press.
    fn pixel_asking(app: &Hani, from: Vec2, voxels: f32) -> Vec2 {
        (1..40_000)
            .map(|step| from - Vec2::new(step as f32 * 0.1, 0.0))
            .find(|pixel| asked_at(app, *pixel) >= voxels)
            .unwrap_or_else(|| panic!("no pixel of the row asks for {voxels} voxels"))
    }

    /// Issue 282: over a hole narrower than the space between the points the
    /// surface is measured at, some sizes of a map fit and some smaller do
    /// not. The size it is held at follows the drag, by no more than one of the
    /// sizes tried is over the last, to the first tried that does not fit, and
    /// stays there. It jumped by 23 voxels and let go again.
    #[test]
    fn the_size_a_map_is_held_at_does_not_jump_over_a_hole() {
        let mut volume = Volume::new(1.0);
        // Ground as wide as the largest asked for, a hole of 4 voxels through
        // it at 100 from the press.
        let (lo, hi) = (glam::IVec3::new(-290, -290, -4), glam::IVec3::new(290, 290, 1));
        volume.edit_voxels(lo, hi, |_, at, _| {
            at.z.max(4.0 - Vec2::new(at.x - 100.0, at.y).length()).clamp(-3.0, 3.0)
        });
        let mut app = app();
        app.doc = hani_core::Document::from_volume(volume).into();
        for kind in [BuiltInMap::Stud, BuiltInMap::Horn] {
            let relief = maps::relief(MapOf::BuiltIn(kind)).expect("a shape");
            let sizes = (300..=510).map(|half| {
                let asked = half as f32 * 0.5;
                let seat = Placed {
                    form: solid::Form::Ball,
                    centre: Vec3::ZERO,
                    frame: glam::Mat3::IDENTITY,
                    half: asked,
                    deep: 1.0,
                };
                let (seat, drapes, held) = app.fit(&relief, seat).held();
                assert!(!drapes.is_empty() && drapes[0].half == seat.half, "{kind:?} at {asked}");
                assert_eq!(held, seat.half < asked);
                (asked, seat.half, held)
            });
            let sizes: Vec<_> = sizes.collect();
            for pair in sizes.windows(2) {
                let (before, after) = (pair[0], pair[1]);
                assert!(
                    (after.1 - before.1).abs() < before.1 * 0.02,
                    "{kind:?}: {before:?}, then {after:?}"
                );
            }
            // Held for good from the first size that does not fit and is tried.
            let last = sizes.last().expect("sizes");
            assert!(last.2 && (225.0..235.0).contains(&last.1), "{kind:?}: {last:?}");
            assert!(sizes.iter().all(|(asked, _, held)| *held || *asked < last.1 + 0.5));
        }
    }

    /// A map dragged far off the edge of the model, with the mirror on, is
    /// held at the largest size whose stamp can be set down, in Sculpt and
    /// in Transform, and the status line says so. It does not take the
    /// application down, it does not vanish, and going on dragging does not
    /// move it (issue 277). **The largest**: a hundredth larger does not
    /// fit, and two drags that ask for different sizes past it are held at
    /// the same one.
    ///
    /// It took the application down: the stamp copied the whole of its box
    /// as the body was before the stroke, as it did until issue 281, the box
    /// grows as the cube of the drag, and the bound on the drag knew nothing
    /// of how much a copy holds. The maintainer's crash was a box of 417 by
    /// 392 by 448 voxels, 73 million samples where a copy holds 67 million.
    ///
    /// A test for each map in each workspace, so that each says what it
    /// found and they run side by side.
    fn dragged_far_it_is_held_at_its_largest(kind: BuiltInMap, workspace: Workspace) {
        let said = format!("{kind:?} in {workspace:?}");
        let mut app = app();
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(workspace)));
        update(&mut app, Message::SymmetryAxisToggled(hani_core::MirrorAxis::X));
        choose(&mut app, Insert::Map(MapOf::BuiltIn(kind)));
        let bodies = app.doc.body_count();
        let before = bricks_each_side(&app);
        // Well to one side of the mirror, so that the middle of the map is
        // not under its own twin.
        let from = Vec2::new(550.0, 300.0);
        press(&mut app, from);
        let (point, normal) = app.inserts.press.expect("the press found the ball");
        assert!(point.x > 15.0, "{said}: the fixture's press is by the mirror plane");
        move_to(&mut app, Vec2::new(-3000.0, 300.0));
        let held = map_half(&app);
        let asked = app.largest_insert_mm() / app.doc.voxel_size();
        eprintln!("{said}: held at {held:.1} voxels from its middle, of {asked:.1} asked for");
        assert!(held < asked, "{said}: {held} voxels is all that was asked for");
        assert!(held > 60.0, "{said}: held to only {held} voxels");
        assert_eq!(
            app.insert_prompt(),
            Some(AT_ITS_LARGEST),
            "{said}: nothing says it is at its largest"
        );
        // It is there, on both sides of the mirror: each of the three maps
        // is solid over its middle, a tenth of its half-width up.
        let over = point + normal * (0.1 * held * app.doc.voxel_size());
        let twin = over * Vec3::new(-1.0, 1.0, 1.0);
        assert!(!solid_at(&self::app(), over), "{said}: the fixture's point is in the ball");
        assert!(solid_at(&app, over), "{said}: nothing was stamped");
        assert!(solid_at(&app, twin), "{said}: nothing was stamped in the mirror");
        it_is_the_largest_that_fits(&app, kind, &said);
        // Further still, the same way: the same map.
        move_to(&mut app, Vec2::new(-6000.0, 300.0));
        let further = map_half(&app);
        assert!(
            (further - held).abs() < 0.25,
            "{said}: it went from {held} to {further} voxels as the drag went on"
        );
        // And two drags that ask for less than the bound and more than
        // fits, a different size each: the same map again, to within what
        // the search for it leaves (a part in four thousand of what is
        // asked, which is a twentieth of a voxel here). The two moves above
        // are both past the bound on a drag, so both ask for the same size
        // and say nothing of that.
        let mut found = Vec::new();
        for voxels in [held + 0.25 * (asked - held), held + 0.75 * (asked - held)] {
            let pixel = pixel_asking(&app, from, voxels);
            let asks = asked_at(&app, pixel);
            assert!(asks < asked, "{said}: the pixel that asks for {voxels} asks for {asks}");
            move_to(&mut app, pixel);
            assert_eq!(app.insert_prompt(), Some(AT_ITS_LARGEST), "{said}: at {asks} voxels");
            found.push((asks, map_half(&app)));
        }
        eprintln!("{said}: asked for and held at, in voxels: {found:?}");
        for (asks, half) in &found {
            assert!(
                (half - held).abs() < 0.25,
                "{said}: asked for {asks} voxels it is held at {half}, and at {held} asked for \
                 {asked}"
            );
        }
        // Turned as it is held, it is still held, and still there.
        move_to(&mut app, Vec2::new(-3000.0, 2400.0));
        assert_eq!(app.insert_prompt(), Some(AT_ITS_LARGEST), "{said}: turned");
        assert!(map_half(&app) > 60.0, "{said}: turned, held to {} voxels", map_half(&app));
        assert!(solid_at(&app, over) && solid_at(&app, twin), "{said}: turned, it is gone");
        // And back in, it is the size of the drag again.
        move_to(&mut app, from + Vec2::new(-30.0, 0.0));
        assert!(map_half(&app) < 60.0, "{said}: it stayed large when dragged back in");
        assert_ne!(app.insert_prompt(), Some(AT_ITS_LARGEST), "{said}");
        move_to(&mut app, Vec2::new(-3000.0, 300.0));
        release(&mut app);
        assert_ne!(app.insert_prompt(), Some(AT_ITS_LARGEST), "{said}: said after the release");
        if workspace == Workspace::Transform {
            assert_eq!(app.doc.body_count(), bodies + 1, "{said}: no body of its own");
            assert_eq!(bricks_each_side(&app), before, "{said}: the body in hand changed");
            let made = app
                .doc
                .nodes()
                .iter()
                .find(|node| node.name == kind.label())
                .and_then(|node| node.volume())
                .expect("the map's body");
            assert!(
                made.sample_world(over) < 0.0 && made.sample_world(twin) < 0.0,
                "{said}: the body of its own is not the map on both sides"
            );
        } else {
            assert!(solid_at(&app, over) && solid_at(&app, twin), "{said}: the release lost it");
        }
    }

    #[test]
    fn a_stud_dragged_far_in_sculpt_is_held_at_its_largest() {
        dragged_far_it_is_held_at_its_largest(BuiltInMap::Stud, Workspace::Sculpt);
    }

    #[test]
    fn a_stud_dragged_far_in_transform_is_held_at_its_largest() {
        dragged_far_it_is_held_at_its_largest(BuiltInMap::Stud, Workspace::Transform);
    }

    #[test]
    fn a_horn_dragged_far_in_sculpt_is_held_at_its_largest() {
        dragged_far_it_is_held_at_its_largest(BuiltInMap::Horn, Workspace::Sculpt);
    }

    #[test]
    fn a_horn_dragged_far_in_transform_is_held_at_its_largest() {
        dragged_far_it_is_held_at_its_largest(BuiltInMap::Horn, Workspace::Transform);
    }

    #[test]
    fn a_shingle_dragged_far_in_sculpt_is_held_at_its_largest() {
        dragged_far_it_is_held_at_its_largest(BuiltInMap::Shingle, Workspace::Sculpt);
    }

    #[test]
    fn a_shingle_dragged_far_in_transform_is_held_at_its_largest() {
        dragged_far_it_is_held_at_its_largest(BuiltInMap::Shingle, Workspace::Transform);
    }

    /// A map of `kind` pressed to the right of the middle of `app`'s body
    /// and dragged far off its edge to the left.
    fn dragged_far(app: Hani, kind: BuiltInMap) -> Hani {
        dragged_far_from(app, kind, Vec2::new(550.0, 330.0))
    }

    /// A map of `kind` pressed at `from` and dragged far off the edge of
    /// `app`'s body to the left.
    fn dragged_far_from(mut app: Hani, kind: BuiltInMap, from: Vec2) -> Hani {
        choose(&mut app, Insert::Map(MapOf::BuiltIn(kind)));
        press(&mut app, from);
        move_to(&mut app, Vec2::new(-3000.0, from.y));
        app
    }

    /// With symmetry on, a map dragged far is held where its stamps
    /// TOGETHER are what one may be, and not each of them: smaller than
    /// with no symmetry, with three mirrors on and with eight copies round
    /// an axis, and still the largest that fits.
    ///
    /// Each was held to that by itself at first, since that is what can be
    /// set down, and a move was then a third of a second for every stamp:
    /// 2.8 seconds with three mirrors and 5.5 with sixteen copies (the
    /// review of pull request 280, in release, before issue 281).
    #[test]
    fn with_symmetry_a_map_is_held_where_its_stamps_together_are_what_one_may_be() {
        use crate::app::RadialMessage;
        use hani_core::MirrorAxis;
        let limit = hani_core::region::MAX_SAMPLES;
        let setups: [(&str, &[MirrorAxis], f32, usize); 2] = [
            ("three mirrors", &[MirrorAxis::X, MirrorAxis::Y, MirrorAxis::Z], 1.0, 8),
            ("eight copies round an axis", &[], 8.0, 8),
        ];
        for kind in BuiltInMap::ALL {
            let alone = dragged_far(app(), kind);
            let alone_half = map_half(&alone);
            let stamps = it_is_the_largest_that_fits(&alone, kind, &format!("{kind:?} alone"));
            assert_eq!(stamps.len(), 1, "{kind:?}: {stamps:?}");
            eprintln!(
                "{kind:?} with no symmetry: held at {alone_half:.1} voxels from its middle, \
                 {} samples of {limit}",
                stamps[0]
            );
            for (name, axes, copies, count) in setups {
                let said = format!("{kind:?} with {name}");
                let mut with = app();
                for axis in axes {
                    update(&mut with, Message::SymmetryAxisToggled(*axis));
                }
                if copies > 1.0 {
                    update(&mut with, Message::Radial(RadialMessage::Copies(copies)));
                    update(&mut with, Message::Radial(RadialMessage::CopiesDone));
                }
                let mut with = dragged_far(with, kind);
                let half = map_half(&with);
                let stamps = it_is_the_largest_that_fits(&with, kind, &said);
                eprintln!(
                    "{said}: held at {half:.1} voxels from its middle, {} samples together \
                     in {} stamps",
                    stamps.iter().sum::<i64>(),
                    stamps.len()
                );
                assert_eq!(stamps.len(), count, "{said}: {stamps:?}");
                // Eight boxes for one: half the size, were a box the cube
                // of the size (arithmetic), and it is nearly that.
                assert!(
                    half < alone_half * 0.7 && half > alone_half * 0.3,
                    "{said}: held at {half} voxels, and at {alone_half} with no symmetry"
                );
                // And it is there, and stays when let go.
                let (point, normal) = with.inserts.press.expect("the press found the ball");
                let over = point + normal * (0.1 * half * with.doc.voxel_size());
                assert!(!solid_at(&app(), over), "{said}: the fixture's point is in the ball");
                assert!(solid_at(&with, over), "{said}: nothing was stamped");
                release(&mut with);
                assert!(solid_at(&with, over), "{said}: the release lost it");
            }
        }
    }

    /// On a body that is not its own mirror image, a map with a twin in
    /// the mirror is held by what both stamps come to, and the twin's is
    /// the larger where the body under it stands higher: a lump to the
    /// left of the mirror, a map pressed to the right of it. Held smaller
    /// than on the ball alone, and still the largest that fits.
    ///
    /// The ball every other test of this presses on is its own mirror
    /// image, so that none of them tells "fits in every mirror" from "fits
    /// in the first" (the review of pull request 280).
    #[test]
    fn a_map_is_held_by_what_fits_in_the_mirror_too() {
        use hani_core::MirrorAxis;
        let mirrored = |mut app: Hani| {
            update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::X));
            app
        };
        // Where the block goes: the pixel of the middle row under which the
        // ball's surface is 40 voxels to the far side of the mirror. And
        // where the map is pressed: the pixel over that point's image in
        // the mirror, so that the map's twin is on the block.
        let voxel = app().doc.voxel_size();
        let looking = {
            let mut looking = app();
            move_to(&mut looking, MIDDLE);
            looking
        };
        let nearest = |pixels: &mut dyn Iterator<Item = Vec2>, to: &dyn Fn(Vec3) -> f32| {
            pixels
                .filter_map(|pixel| looking.surface_under(pixel).map(|at| (pixel, at)))
                .min_by(|one, other| to(one.1).total_cmp(&to(other.1)))
                .expect("the ball is on the screen")
        };
        let (block_pixel, block_at) =
            nearest(&mut (100..700).map(|x| Vec2::new(x as f32, 300.0)), &|at: Vec3| {
                (at.x + 40.0 * voxel).abs()
            });
        let image = block_at * Vec3::new(-1.0, 1.0, 1.0);
        let (coarse, _) = nearest(
            &mut (0..100 * 75)
                .map(|index| Vec2::new((index % 100) as f32, (index / 100) as f32) * 8.0),
            &|at: Vec3| (at - image).length(),
        );
        let (press_pixel, press_at) = nearest(
            &mut (0..17 * 17).map(|index| {
                coarse + Vec2::new((index % 17) as f32 - 8.0, (index / 17) as f32 - 8.0)
            }),
            &|at: Vec3| (at - image).length(),
        );
        assert!(
            (press_at - image).length() < 2.0 * voxel,
            "the fixture's mirror image is not on the screen: {press_at} for {image}"
        );
        // A block set down by a drag: it stands out of the ball there, and
        // nothing does in its mirror image.
        let lumped = || {
            let mut lumped = app();
            choose(&mut lumped, Insert::Shape(Form::Box));
            drag(&mut lumped, block_pixel, block_pixel - Vec2::new(0.0, 90.0));
            lumped
        };
        {
            let over = block_at + block_at.normalize() * (8.0 * voxel);
            let twin = over * Vec3::new(-1.0, 1.0, 1.0);
            let block = lumped();
            eprintln!(
                "the block, pressed at {block_pixel} which is {block_at}: {:?} bricks each \
                 side of the mirror, {:?} on the ball alone; the map pressed at {press_pixel}",
                bricks_each_side(&block),
                bricks_each_side(&app())
            );
            assert!(!solid_at(&app(), over), "the fixture's point is in the ball");
            assert!(solid_at(&block, over), "the fixture's block is not where it was set down");
            assert!(!solid_at(&block, twin), "the fixture's block is on both sides of the mirror");
        }
        let mut found = Vec::new();
        for kind in BuiltInMap::ALL {
            let plain = dragged_far_from(mirrored(app()), kind, press_pixel);
            let lump = dragged_far_from(mirrored(lumped()), kind, press_pixel);
            let said = format!("{kind:?} with its twin on a block");
            it_is_the_largest_that_fits(&plain, kind, &format!("{kind:?} on the ball"));
            let stamps = it_is_the_largest_that_fits(&lump, kind, &said);
            eprintln!(
                "{said}: held at {:.1} voxels from its middle, {:.1} on the ball alone; its \
                 stamp is {} voxels and its twin's {}",
                map_half(&lump),
                map_half(&plain),
                stamps[0],
                stamps[1]
            );
            found.push((said, map_half(&lump), map_half(&plain), stamps));
        }
        for (said, half, plain, stamps) in found {
            assert_eq!(stamps.len(), 2, "{said}: {stamps:?}");
            assert!(
                stamps[1] as f64 > stamps[0] as f64 * 1.03,
                "{said}: the fixture's twin is not the larger stamp: {stamps:?}"
            );
            assert!(half < plain - 1.0, "{said}: held at {half} voxels, {plain} on the ball");
        }
    }

    /// What a move of a map held at its largest costs with symmetry on,
    /// and how much of it is finding the size. A measurement, run by hand
    /// in release: `cargo test --release -p hani-app -- --ignored
    /// what_a_held_map_costs_with_symmetry --nocapture --test-threads=1`.
    #[test]
    #[ignore = "a measurement, not a claim: run by hand, in release"]
    fn what_a_held_map_costs_with_symmetry() {
        use crate::app::RadialMessage;
        use hani_core::MirrorAxis;
        let setups: [(&str, &[MirrorAxis], f32); 6] = [
            ("no mirror", &[], 1.0),
            ("mirror X", &[MirrorAxis::X], 1.0),
            ("mirrors X Y Z", &[MirrorAxis::X, MirrorAxis::Y, MirrorAxis::Z], 1.0),
            ("radial 8", &[], 8.0),
            ("radial 16", &[], 16.0),
            ("radial 16 and mirrors X Y Z", &[MirrorAxis::X, MirrorAxis::Y, MirrorAxis::Z], 16.0),
        ];
        for kind in BuiltInMap::ALL {
            for (name, axes, copies) in setups {
                let mut app = app();
                for axis in axes {
                    update(&mut app, Message::SymmetryAxisToggled(*axis));
                }
                if copies > 1.0 {
                    update(&mut app, Message::Radial(RadialMessage::Copies(copies)));
                    update(&mut app, Message::Radial(RadialMessage::CopiesDone));
                }
                choose(&mut app, Insert::Map(MapOf::BuiltIn(kind)));
                press(&mut app, Vec2::new(550.0, 330.0));
                let started = web_time::Instant::now();
                move_to(&mut app, Vec2::new(-3000.0, 330.0));
                let first = started.elapsed().as_secs_f64() * 1000.0;
                tally::clock(true);
                let started = web_time::Instant::now();
                let moves = 3;
                let mut remesh = 0.0;
                for step in 0..moves {
                    move_to(&mut app, Vec2::new(-3000.0 - step as f32, 330.0));
                    remesh += f64::from(app.perf.remesh_ms) / f64::from(moves);
                }
                let each = started.elapsed().as_secs_f64() * 1000.0 / f64::from(moves);
                let parts = parts_of_a_move(moves);
                let half = map_half(&app);
                let held = app.insert_prompt() == Some(AT_ITS_LARGEST);
                let stamps = stamps_at(&app, kind, 1.0).expect("what was set down fits");
                let search = {
                    let relief = maps::relief(MapOf::BuiltIn(kind)).expect("a shape");
                    let asked = Placed { half: app.largest_insert_mm(), ..map_seat(&app) };
                    let started = web_time::Instant::now();
                    std::hint::black_box(app.fit(&relief, asked).held());
                    started.elapsed().as_secs_f64() * 1000.0
                };
                let started = web_time::Instant::now();
                update(
                    &mut app,
                    Message::Pointer(PointerEvent::Released { button: PointerButton::Left }),
                );
                let released = started.elapsed().as_secs_f64() * 1000.0;
                eprintln!(
                    "{kind:?}, {name} ({} stamps, {} samples together): held {held} at {:.0} \
                     voxels across: the first move {first:.0} ms, then {each:.0} ms a move, \
                     {search:.0} ms of it finding the size, {parts}, the remesh {remesh:.0}; \
                     {released:.0} ms the release",
                    stamps.len(),
                    stamps.iter().sum::<i64>(),
                    half * 2.0
                );
            }
        }
    }

    /// What a map set down as a body of its own is held to, counted in
    /// voxels over a box of `reach` voxels about `about` and over the whole
    /// of `made`: `before` is the body it was draped on and `shown` that
    /// body with the map stamped into it, which is what the drag showed.
    ///
    /// * `plate`: voxels inside `made` further than three voxels from every
    ///   place where the two differ by more than half a voxel. Where the map
    ///   does nothing there is to be nothing.
    /// * `proud`: voxels inside `made` that are outside what the drag showed
    ///   by a voxel or more.
    /// * `missing`: voxels the map raised, inside what the drag showed by
    ///   more than a voxel and outside the body before, that `made` united
    ///   with the body does not hold. Nought by the lifted body's own rule,
    ///   which keeps any piece with such a voxel in it: it holds the
    ///   bookkeeping, and what can fail is [`apart`].
    struct Judged {
        inside: usize,
        plate: usize,
        proud: usize,
        missing: usize,
    }

    fn judge(made: &Volume, before: &Volume, shown: &Volume, about: Vec3, reach: f32) -> Judged {
        use glam::IVec3;
        let voxel_size = made.voxel_size();
        let middle = (about / voxel_size).round().as_ivec3();
        let (mut lo, mut hi) =
            (middle - IVec3::splat(reach as i32), middle + IVec3::splat(reach as i32));
        if let Some((low, high)) = made.world_bounds() {
            let (low, high) = made.voxel_bounds(low, high);
            (lo, hi) = (lo.min(low), hi.max(high));
        }
        let size = hi - lo + IVec3::ONE;
        let index = |voxel: IVec3| {
            let local = voxel - lo;
            (local.cmpge(IVec3::ZERO).all() && local.cmplt(size).all())
                .then(|| (local.x + local.y * size.x + local.z * size.x * size.y) as usize)
        };
        let mut differs = vec![false; (size.x * size.y * size.z) as usize];
        let mut judged = Judged { inside: 0, plate: 0, proud: 0, missing: 0 };
        let each = |visit: &mut dyn FnMut(IVec3)| {
            for z in lo.z..=hi.z {
                for y in lo.y..=hi.y {
                    for x in lo.x..=hi.x {
                        visit(IVec3::new(x, y, z));
                    }
                }
            }
        };
        each(&mut |voxel| {
            let (was, is) = (before.sample_voxel(voxel), shown.sample_voxel(voxel));
            if (is - was).abs() > 0.5 {
                differs[index(voxel).expect("in the box")] = true;
            }
        });
        each(&mut |voxel| {
            let (was, is, own) =
                (before.sample_voxel(voxel), shown.sample_voxel(voxel), made.sample_voxel(voxel));
            if was > 0.0 && is < -1.0 && own >= 0.0 {
                judged.missing += 1;
            }
            if own >= 0.0 {
                return;
            }
            judged.inside += 1;
            if is >= 1.0 {
                judged.proud += 1;
            }
            let near = (-3..=3).any(|z| {
                (-3..=3).any(|y| {
                    (-3..=3).any(|x| {
                        let off = IVec3::new(x, y, z);
                        off.length_squared() <= 9
                            && index(voxel + off).is_some_and(|index| differs[index])
                    })
                })
            });
            if !near {
                judged.plate += 1;
            }
        });
        judged
    }

    /// How far along `way` from `from` a field first says inside, in
    /// voxels, looked for an eighth of a voxel at a time out to `reach`.
    fn first_inside(
        field: &dyn Fn(Vec3) -> f32,
        from: Vec3,
        way: Vec3,
        reach: f32,
        voxel: f32,
    ) -> Option<f32> {
        (0..=(reach * 8.0) as usize)
            .map(|step| step as f32 / 8.0)
            .find(|along| field(from + way * (along * voxel)) < 0.0)
    }

    /// **The measure of a map's own body that can fail**: the furthest, in
    /// voxels, that the surface the drag showed is from the body before
    /// united with the body made, and at how many points that was
    /// measured. The points are where 33 by 33 lines along `out`, over the
    /// map's square about `about` and a fifth past it, first meet the body
    /// shown, wherever the map raised the surface by a third of a voxel or
    /// more; and how far each is from the union is the least over the
    /// twenty-six ways to a voxel's neighbours, the line itself and the two
    /// bodies' own normals. The core's tests say why not down the line
    /// alone (`solid/lifted/tests.rs`, `apart`); this is that measure, to
    /// an eighth of a voxel.
    fn apart(
        made: &Volume,
        before: &Volume,
        shown: &Volume,
        about: Vec3,
        out: Vec3,
        half: f32,
    ) -> (f32, usize) {
        let voxel = made.voxel_size();
        let now = |at: Vec3| shown.sample_world(at);
        let was = |at: Vec3| before.sample_world(at);
        let united = |at: Vec3| before.sample_world(at).min(made.sample_world(at));
        let across = out.any_orthonormal_vector();
        let up = out.cross(across);
        let top = 1.3 * half / voxel + 8.0;
        let mut ways: Vec<Vec3> = (0..27)
            .filter(|index| *index != 13)
            .map(|index| glam::IVec3::new(index % 3, index / 3 % 3, index / 9) - glam::IVec3::ONE)
            .map(|step| step.as_vec3().normalize())
            .collect();
        let (mut worst, mut lines) = (0.0_f32, 0);
        for index in 0..33 * 33 {
            let (u, v) =
                ((index % 33) as f32 / 16.0 * 1.2 - 1.2, (index / 33) as f32 / 16.0 * 1.2 - 1.2);
            let start = about + (across * u + up * v) * half + out * (top * voxel);
            let Some(met) = first_inside(&now, start, -out, 2.0 * top, voxel) else {
                continue;
            };
            let ground = first_inside(&was, start, -out, 2.0 * top, voxel);
            if met == 0.0 || ground.is_some_and(|ground| ground < met + 0.33) {
                continue;
            }
            let point = start - out * (met * voxel);
            ways.truncate(26);
            ways.push(-out);
            ways.extend((-shown.gradient_world(point)).try_normalize());
            ways.extend((-before.gradient_world(point)).try_normalize());
            let nearest = ways
                .iter()
                .filter_map(|way| first_inside(&united, point, *way, 4.0, voxel))
                .fold(f32::INFINITY, f32::min);
            lines += 1;
            worst = worst.max(nearest);
        }
        (worst, lines)
    }

    /// A map released in Transform, where an insert is a body of its own,
    /// is what the map added to the body it was draped on and nothing where
    /// the map did nothing: no square plate under it (issue 278). United
    /// with the body it was draped on it is what the drag showed, its
    /// surface nowhere more than a voxel from that one. The
    /// maintainer: "Displacement brushes look nice until released, then the
    /// brush and some kind of square base is inserted as well."
    ///
    /// For each of the three maps that come with the application, the same
    /// drag in Sculpt is what the drag showed, and the body released in
    /// Transform is judged against it.
    #[test]
    fn a_map_released_in_transform_has_no_plate() {
        let (point, _) = on_the_ball(MIDDLE);
        let to = MIDDLE + Vec2::new(60.0, 0.0);
        let half = (on_the_ball(to).0 - point).length();
        let mut found = Vec::new();
        for kind in BuiltInMap::ALL {
            let dragged = |workspace: Workspace| {
                let mut app = app();
                update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(workspace)));
                choose(&mut app, Insert::Map(MapOf::BuiltIn(kind)));
                drag(&mut app, MIDDLE, to);
                app
            };
            let (fresh, shown, apart) =
                (self::app(), dragged(Workspace::Sculpt), dragged(Workspace::Transform));
            assert_eq!(apart.status, format!("{} added as a body of its own", kind.label()));
            assert!(same_field(&apart, &fresh), "{kind:?}: the body in hand changed");
            let made = apart
                .doc
                .nodes()
                .iter()
                .find(|node| node.name == kind.label())
                .and_then(|node| node.volume())
                .expect("the map's body");
            let reach = 2.5 * half / made.voxel_size();
            let judged =
                judge(made, fresh.doc.active_volume(), shown.doc.active_volume(), point, reach);
            let (worst, lines) = self::apart(
                made,
                fresh.doc.active_volume(),
                shown.doc.active_volume(),
                point,
                point.normalize(),
                half,
            );
            eprintln!(
                "{kind:?}, {:.0} voxels from its middle: {} voxels inside, {} of a plate, \
                 {} proud of what the drag showed, {} of what it raised missing; united with \
                 the ball, {worst:.2} voxels from what the drag showed at worst, on {lines} lines",
                half / made.voxel_size(),
                judged.inside,
                judged.plate,
                judged.proud,
                judged.missing
            );
            found.push((kind, judged, worst, lines));
        }
        // Each map is measured before any is judged, so that a run says
        // what all three came to.
        for (kind, judged, worst, lines) in found {
            assert!(judged.inside > 500, "{kind:?}: a body of {} voxels", judged.inside);
            assert_eq!(judged.plate, 0, "{kind:?}: voxels of a plate where the map does nothing");
            assert_eq!(judged.proud, 0, "{kind:?}: voxels outside what the drag showed");
            assert_eq!(judged.missing, 0, "{kind:?}: voxels of what the map raised are missing");
            assert!(lines > 30, "{kind:?}: measured on only {lines} lines");
            assert!(
                worst <= 1.0,
                "{kind:?}: united with the ball its surface is {worst} voxels from the one the \
                 drag showed"
            );
        }
    }

    /// With the invert key held in Transform a map's own body is what the
    /// map takes away, as the cutter: the socket a stud turned inside out
    /// digs, standing a voxel or two out of the surface it was dug from
    /// and no further, and the body in hand is as it was.
    #[test]
    fn a_map_released_in_transform_with_the_invert_key_is_its_cutter() {
        let (point, out) = on_the_ball(MIDDLE);
        let to = MIDDLE + Vec2::new(60.0, 0.0);
        let half = (on_the_ball(to).0 - point).length();
        let mut app = app();
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
        choose(&mut app, Insert::Map(MapOf::BuiltIn(BuiltInMap::Stud)));
        app.control = true;
        drag(&mut app, MIDDLE, to);
        app.control = false;
        assert_eq!(app.status, "Stud added as a body of its own");
        assert!(same_field(&app, &self::app()), "the body in hand changed");
        let cutter = app
            .doc
            .nodes()
            .iter()
            .find(|node| node.name == "Stud")
            .and_then(|node| node.volume())
            .expect("the map's body");
        // The stud is 0.63 of the square's half-width high, so its socket
        // is as deep.
        assert!(cutter.sample_world(point - out * (half * 0.3)) < 0.0, "no socket in the cutter");
        assert!(cutter.sample_world(point - out * (half * 0.8)) > 0.0, "the cutter is too deep");
        let voxel = cutter.voxel_size();
        assert!(cutter.sample_world(point + out * voxel) < 0.0, "the cutter stops at the surface");
        assert!(cutter.sample_world(point + out * (voxel * 4.0)) > 0.0, "the cutter stands proud");
        // Nothing of it out at the rim of the square, where the map does
        // nothing: no plate.
        let across = (on_the_ball(to).0 - point).normalize();
        let rim = point + across * (half * 0.95);
        assert!(
            (-3..=3).all(|step| cutter.sample_world(rim + out * (step as f32 * voxel)) > 0.0),
            "the cutter has a plate out to the rim of its square"
        );
    }

    /// How many bricks of the body in hand there are on each side of the
    /// mirror plane across X: cheap enough to ask of a body with a map 300
    /// voxels across on it, where counting voxels is not.
    fn bricks_each_side(app: &Hani) -> (usize, usize) {
        let volume = app.doc.active_volume();
        let left = volume.brick_coords().filter(|coord| coord.max_voxel().x < 0).count();
        let right = volume.brick_coords().filter(|coord| coord.origin().x > 0).count();
        (left, right)
    }

    /// The soft join goes wider than the field's own distances: a shape
    /// set down with the widest fills more of the crease than one with
    /// the widest there was before, a shape taken out leaves a rounder
    /// rim, dragging it about leaves no trace of where it has been, and
    /// one undo takes the shape and its join together.
    #[test]
    fn a_shape_is_joined_as_softly_as_is_asked() {
        let with = |blend: f32, cut: bool| {
            let mut app = app();
            choose(&mut app, Insert::Shape(Form::Ball));
            set(&mut app, AddMessage::BlendChanged(blend));
            assert_eq!(app.inserts.blend, blend);
            app.control = cut;
            press(&mut app, MIDDLE);
            for far in [30.0, 70.0, 40.0] {
                move_to(&mut app, MIDDLE + Vec2::new(far, 0.0));
            }
            release(&mut app);
            app.control = false;
            app
        };
        let (plain, narrow, wide) =
            (with(0.0, false), with(2.0, false), with(BLEND_SPEC.most(), false));
        let (plain_count, narrow_count, wide_count) =
            (solid_voxels(&plain), solid_voxels(&narrow), solid_voxels(&wide));
        assert!(
            narrow_count > plain_count && wide_count > narrow_count,
            "inside: {plain_count} joined plainly, {narrow_count} over 2, {wide_count} over {}",
            BLEND_SPEC.most()
        );
        // The same drag that went straight there.
        let mut straight = app();
        choose(&mut straight, Insert::Shape(Form::Ball));
        set(&mut straight, AddMessage::BlendChanged(BLEND_SPEC.most()));
        drag(&mut straight, MIDDLE, MIDDLE + Vec2::new(40.0, 0.0));
        assert!(
            same_field(&straight, &wide),
            "a wide join left a trace of where the shape had been"
        );

        // One undo takes the join off the body in hand, leaving the shape
        // placed beside it. See `app/placed.rs`.
        let mut undone = with(BLEND_SPEC.most(), false);
        update(&mut undone, Message::Undo);
        assert!(same_field(&undone, &app()), "a shape and its wide join were not one undo");

        let (cut, cut_wide) = (with(0.0, true), with(BLEND_SPEC.most(), true));
        assert!(
            solid_voxels(&cut_wide) < solid_voxels(&cut),
            "a socket with a wide join is no rounder at the rim"
        );
    }

    /// In Sculpt the release places the shape: the body in hand is as it
    /// was, beside it in a new folder that combines them is the shape,
    /// added, or cut where Ctrl was held, with the brush's soft join; the
    /// next press joins it, and so does putting the insert away. See
    /// `app/placed.rs`.
    #[test]
    fn a_shape_is_placed_and_joined_when_done() {
        let mut app = self::app();
        let body = app.doc.active();
        choose(&mut app, Insert::Shape(Form::Ball));
        set(&mut app, AddMessage::BlendChanged(2.0));
        drag_placing(&mut app, MIDDLE, MIDDLE + Vec2::new(40.0, 0.0));
        assert!(same_field(&app, &self::app()), "the body in hand changed before the join");
        let folder = app.waiting_shape().expect("placed");
        assert!(app.doc.combines(folder));
        let rows = app.doc.children_of(folder);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0], body, "the body in hand is not the base");
        let shape = app.doc.bool_state(rows[1]);
        assert_eq!((shape.op, shape.blend), (hani_core::combine::BoolOp::Add, 4));
        assert_eq!(app.doc.active(), body, "the body in hand changed");

        // The next press joins it, and places the next.
        let name = app.doc.node(body).expect("the body").name.clone();
        drag_placing(&mut app, MIDDLE + Vec2::new(0.0, 60.0), MIDDLE + Vec2::new(30.0, 60.0));
        assert!(!same_field(&app, &self::app()), "the first shape was never joined");
        let second = app.waiting_shape().expect("placed again");
        assert_ne!(second, folder);

        // A cut, with Ctrl held, joins what is placed and is then made at
        // once: no cutter is left placed, drawn see-through over its hole
        // until something joins it (the maintainer, 2026-11-28: "it should
        // just avoid that as it takes a click to dismiss"). One body, named
        // as it was, with less in it than before; and one undo takes the
        // cut back, and no more than the cut.
        let filled =
            |app: &Hani| hani_core::testing::solid_voxels(app.doc.volume(body).expect("the body"));
        app.control = true;
        drag_placing(&mut app, MIDDLE + Vec2::new(-50.0, -40.0), MIDDLE + Vec2::new(-20.0, -40.0));
        app.control = false;
        assert!(app.waiting_shape().is_none(), "a cut was left placed");
        assert_eq!(app.doc.node_count(), 1, "the cut was not made at once");
        assert_eq!(app.doc.active(), body);
        assert_eq!(app.doc.node(body).expect("the body").name, name, "the body was renamed");
        let cut = filled(&app);
        update(&mut app, Message::Undo);
        assert_eq!(app.doc.node_count(), 1, "undoing the cut brought a folder back");
        let before_the_cut = filled(&app);
        assert!(cut < before_the_cut, "the cut took nothing out: {cut} of {before_the_cut}");
        update(&mut app, Message::Redo);
        assert_eq!(filled(&app), cut);

        // A shape placed, and the insert put away: that joins it. One body
        // again, named as it was.
        drag_placing(&mut app, MIDDLE + Vec2::new(0.0, -60.0), MIDDLE + Vec2::new(30.0, -60.0));
        assert!(app.waiting_shape().is_some());
        update(&mut app, Message::Add(AddMessage::Chosen(None)));
        assert!(app.waiting_shape().is_none());
        assert_eq!(app.doc.node_count(), 1, "the shapes were not joined into the body");
        assert_eq!(app.doc.active(), body);
        assert_eq!(app.doc.node(body).expect("the body").name, name, "the body was renamed");
    }

    /// A drag that leaves the shape placed, not joined: the release alone.
    fn drag_placing(app: &mut Hani, from: Vec2, to: Vec2) {
        press(app, from);
        for step in 1..=12 {
            move_to(app, from.lerp(to, step as f32 / 12.0));
        }
        update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
    }

    /// The largest shape comes from the memory there is: on an empty
    /// document at the default voxel, more than the 160 voxels it was held
    /// to before.
    #[test]
    fn the_largest_shape_comes_from_the_memory_there_is() {
        let app = self::app();
        let voxels = app.largest_insert_mm() / app.doc.voxel_size();
        assert!(voxels > 160.0, "{voxels} voxels");
    }

    /// As a body of its own: the body in hand is exactly as it was, the
    /// shape is a new body beside it, and one undo takes that away. A body
    /// of the document is lent as a shape the same way, the one in hand
    /// among them.
    #[test]
    fn what_is_added_can_be_a_body_of_its_own() {
        let (point, out) = on_the_ball(MIDDLE);
        let mut app = app();
        let first = app.doc.active();
        choose(&mut app, Insert::Shape(Form::Cone));
        set(&mut app, AddMessage::SeparateToggled(true));
        press(&mut app, MIDDLE);
        move_to(&mut app, MIDDLE + Vec2::new(45.0, 10.0));
        // While it is dragged it is shown, coarse, over the body in hand,
        // which it does not touch. See `app/insert_preview.rs`.
        assert!(!app.inserts.preview.is_empty(), "nothing was shown during the drag");
        assert!(same_field(&app, &self::app()), "the drag changed the body in hand");
        release(&mut app);
        assert_eq!(app.doc.body_count(), 2);
        assert_eq!(app.doc.active(), first, "the body in hand changed");
        assert!(same_field(&app, &self::app()), "something was left in the body in hand");
        assert_eq!(app.status, "Cone added as a body of its own");
        let added = app.doc.nodes().iter().find(|node| node.id != first).expect("a second body");
        assert_eq!(added.name, "Cone");
        let cone = added.volume().expect("a body has a field");
        assert!(
            cone.sample_world(point + out * 1.0) < 0.0,
            "the new body is not where the press was"
        );
        update(&mut app, Message::Undo);
        assert_eq!(app.doc.body_count(), 1);
        assert!(!app.history.can_undo(), "the drag left a second thing to undo");

        // The ball itself, lent as a shape and baked into itself: a small
        // ball on the ball.
        choose(&mut app, Insert::Body(first));
        assert_eq!(app.live_brush_name(), "INSERT: BODY 1");
        set(&mut app, AddMessage::SeparateToggled(false));
        set(&mut app, AddMessage::LiftChanged(1.0));
        drag(&mut app, MIDDLE, MIDDLE + Vec2::new(40.0, 0.0));
        assert_eq!(app.doc.body_count(), 1);
        assert!(solid_at(&app, point + out * 2.0), "the lent body was not set down");
        // And as a body of its own.
        set(&mut app, AddMessage::SeparateToggled(true));
        drag(&mut app, Vec2::new(300.0, 250.0), Vec2::new(340.0, 250.0));
        assert_eq!(app.doc.body_count(), 2);
        assert_eq!(app.doc.nodes().iter().filter(|node| node.name == "Insert").count(), 1);
        // A body that is gone cannot be lent.
        choose(&mut app, Insert::Body(NodeId(987_654)));
        assert_eq!(app.status, "that body is not in the document any more");
    }

    /// Stamps of Smooth kept back, in a stroke left open, on the far side
    /// of the ball from the pointer: as a frame of Smooth leaves them before
    /// its end. Bumps are drawn there first, so that the smoothing has
    /// something to move. Then `after`, with the frame still open.
    fn smooth_kept_behind(app: &mut Hani, after: fn(&mut Hani)) {
        let (front, _) = on_the_ball(MIDDLE);
        let back = -front;
        let across = back.normalize().any_orthogonal_vector();
        let brush =
            |kind, radius| hani_core::Brush { kind, radius, strength: 0.8, ..Default::default() };
        let volume = app.doc.active_volume_mut();
        volume.begin_stroke();
        for (brush, steps) in
            [(brush(BrushKind::Draw, 4.0), -2..=2), (brush(BrushKind::Smooth, 8.0), -3..=3)]
        {
            for step in steps {
                let point = (back + across * (step as f32 * 2.0)).normalize() * back.length();
                let normal = volume.gradient_world(point);
                let stamp = hani_core::Stamp::new(point, normal, BrushDirection::Add);
                brush.apply(volume, &stamp, &mut app.brush_scratch);
            }
        }
        assert!(app.brush_scratch.frame_open(), "the fixture keeps no stamp of Smooth back");
        after(app);
    }

    /// An insert set down while a frame of Smooth holds stamps back
    /// finishes the frame before it writes, through the door
    /// (`hani_core::brush::door`, issue 430): the same field as with the
    /// frame ended by hand first. A laid cable writes by `add_pieces`, dragged
    /// or along a sketch at Apply (`lay_cable`), and a map by `set_map`.
    /// Before, the first write went over the field the kept stamps were made
    /// against, and the frame's end stopped a debug build; a release build
    /// dropped the stamps.
    #[test]
    fn an_insert_finishes_a_held_smooth_before_it_writes() {
        // Its state is reached by hand: Smooth stamped straight onto
        // `app.brush_scratch`. No road a person can take leads there today,
        // since every event handled ends the frame and a change of the
        // modifiers handles the moves waiting (the review of pull request
        // 587). The settle guards a later change to how moves are batched.
        let (from, to) = (Vec2::new(340.0, 300.0), Vec2::new(460.0, 300.0));
        // The press, then the moves of the drag in one frame: a frame
        // handled with nothing set down in it ends Smooth's frame at its
        // end (`Hani::handle_moves`), and the first write would come after
        // that.
        let dragged = |app: &mut Hani| {
            press(app, from);
            for step in 1..=12 {
                let at = from.lerp(to, step as f32 / 12.0);
                let position = iced::Vector::new(at.x, at.y);
                drop(app.update(Message::Pointer(PointerEvent::Moved { position, size: SIZE })));
            }
            app.handle_moves();
            release(app);
        };
        // The cable at a sketch's Apply, along the same line on the model.
        let line: Vec<Vec3> =
            (0..=6).map(|step| on_the_ball(from.lerp(to, step as f32 / 6.0)).0).collect();
        let applied = |app: &mut Hani| {
            app.lay_cable(&line, false, BrushDirection::Add);
        };
        type Lay<'a> = &'a dyn Fn(&mut Hani);
        let cases: [(&str, Insert, Lay); 3] = [
            ("a laid cable dragged", Insert::Laid, &dragged),
            ("a map dragged", Insert::Map(MapOf::BuiltIn(BuiltInMap::Stud)), &dragged),
            ("a laid cable at Apply", Insert::Laid, &applied),
        ];
        for (case, what, lay) in cases {
            let set_down = |after: fn(&mut Hani)| {
                let mut app = app();
                choose(&mut app, what);
                update(&mut app, Message::Brush(BrushMessage::Radius(2.0)));
                smooth_kept_behind(&mut app, after);
                lay(&mut app);
                app
            };
            let by_hand =
                set_down(|app| app.brush_scratch.finish_frame(app.doc.active_volume_mut()));
            // The kept stamps forgotten, as a release build forgot them: the
            // fixture's smoothing is something to lose.
            let forgotten = set_down(|app| {
                app.brush_scratch = BrushScratch::new();
                app.brush_scratch.smooth_by_frames(true);
            });
            assert!(!same_field(&by_hand, &forgotten), "{case}: the kept stamps move nothing");
            let through_the_door = set_down(|_| {});
            assert!(
                same_field(&by_hand, &through_the_door),
                "{case} did not finish the held Smooth before it wrote"
            );
        }
    }

    /// A cable laid by a drag follows the model: it is on it from end to
    /// end and nowhere far off it, is as thick as the brush, has the ends
    /// it was given, and is one undo.
    #[test]
    fn a_cable_is_laid_along_the_model() {
        let (from, to) = (Vec2::new(300.0, 300.0), Vec2::new(500.0, 300.0));
        let mut app = app();
        choose(&mut app, Insert::Laid);
        assert_eq!(app.live_brush_name(), "CABLE");
        set(&mut app, AddMessage::LiftChanged(1.0));
        update(&mut app, Message::Brush(BrushMessage::Radius(2.0)));
        drag(&mut app, from, to);
        let radius = super::super::MODEL_RADIUS_MM;
        // Along the drag the cable is there, resting on the ball: solid a
        // radius off the surface, and air three off it.
        for part in [0.1, 0.5, 0.9] {
            let (point, out) = on_the_ball(from.lerp(to, part));
            assert!(solid_at(&app, point + out * 2.0), "no cable {part} of the way along");
            assert!(!solid_at(&app, point + out * 5.0), "the cable is off the model at {part}");
        }
        // Nothing of it is further from the ball than its own thickness:
        // it did not climb. (The first cable did, toward the eye, and
        // filled the view.)
        let (low, high) = app.doc.active_volume().surface_bounds().expect("a surface");
        let furthest = low.abs().max(high.abs()).max_element();
        assert!(
            furthest < radius + 2.0 * 2.0 + 1.5,
            "the cable reaches {furthest} mm from the middle"
        );
        let runs =
            app.inserts.pieces.iter().filter(|piece| matches!(piece, Piece::Step(_))).count();
        assert!(runs >= 5, "a cable of {runs} runs");
        update(&mut app, Message::Undo);
        assert!(same_field(&app, &self::app()), "a cable was not one undo");

        // With ends: a piece at each, wider than the cable.
        set(&mut app, AddMessage::StartChosen(End::Ball));
        set(&mut app, AddMessage::EndChosen(End::Flange));
        drag(&mut app, from, to);
        let ends =
            app.inserts.pieces.iter().filter(|piece| matches!(piece, Piece::Placed(_))).count();
        assert_eq!(ends, 2);
        let (start, out) = on_the_ball(from);
        assert!(solid_at(&app, start + out * 2.0 + Vec3::Y * 3.0), "no ball at the start");
    }

    /// A cable hung between two points ends at both and sags between
    /// them, by more for more sag, and a straight one does not.
    #[test]
    fn a_cable_is_hung_between_two_points() {
        // Two points low on the ball, either side of its middle. The
        // straight line between two points on a ball is inside the ball,
        // so a taut cable here is out of sight but for its ends, and one
        // with enough slack hangs out under the ball where it can be
        // found.
        let (from, to) = (Vec2::new(250.0, 420.0), Vec2::new(550.0, 420.0));
        let hung = |sag: f32| {
            let mut app = app();
            choose(&mut app, Insert::Hung);
            set(&mut app, AddMessage::LiftChanged(1.0));
            set(&mut app, AddMessage::SagChanged(sag));
            update(&mut app, Message::Brush(BrushMessage::Radius(1.5)));
            // Counted before the release, which hands the pieces to the
            // body the cable is placed as. See `app/placed.rs`.
            press(&mut app, from);
            for step in 1..=12 {
                move_to(&mut app, from.lerp(to, step as f32 / 12.0));
            }
            let runs =
                app.inserts.pieces.iter().filter(|piece| matches!(piece, Piece::Step(_))).count();
            assert_eq!(runs, HUNG_RUNS);
            release(&mut app);
            app
        };
        let (taut, slack) = (hung(0.0), hung(0.6));
        assert_eq!(taut.live_brush_name(), "HUNG CABLE");
        let ((a, out_a), (b, out_b)) = (on_the_ball(from), on_the_ball(to));
        let (start, end) = (a + out_a * 1.5, b + out_b * 1.5);
        for app in [&taut, &slack] {
            assert!(solid_at(app, start) && solid_at(app, end), "the cable is not at its ends");
        }
        // Half way, and down by the sag of the span: under the ball, where
        // there is nothing but the slack cable.
        let hanging = (start + end) * 0.5 - Vec3::Y * (start.distance(end) * 0.6);
        assert!(
            hanging.length() > super::super::MODEL_RADIUS_MM + 3.0,
            "the fixture's cable does not hang clear of the ball: {hanging}"
        );
        assert!(!solid_at(&taut, hanging), "a taut cable sagged");
        assert!(solid_at(&slack, hanging), "the slack cable does not sag to where it should");
        // One undo each.
        let mut undone = slack;
        update(&mut undone, Message::Undo);
        assert!(same_field(&undone, &self::app()));
    }

    /// With the mirror on, what is added is added on both sides.
    #[test]
    fn what_is_added_is_mirrored() {
        let at = Vec2::new(480.0, 300.0);
        let (point, out) = on_the_ball(at);
        assert!(point.x > 3.0, "the fixture's press is on the mirror plane");
        let mut app = app();
        update(&mut app, Message::SymmetryAxisToggled(hani_core::MirrorAxis::X));
        choose(&mut app, Insert::Shape(Form::Ball));
        set(&mut app, AddMessage::LiftChanged(0.0));
        drag(&mut app, at, at + Vec2::new(25.0, 0.0));
        let flip = Vec3::new(-1.0, 1.0, 1.0);
        assert!(solid_at(&app, point + out * 1.0));
        assert!(solid_at(&app, (point + out * 1.0) * flip), "nothing on the other side");
        // And as a body of its own, both sides are in the one body.
        set(&mut app, AddMessage::SeparateToggled(true));
        drag(&mut app, at, at + Vec2::new(25.0, 0.0));
        let made = app.doc.nodes().iter().find(|node| node.name == "Ball").expect("a ball");
        let made = made.volume().expect("a field");
        assert!(made.sample_world(point + out * 1.0) < 0.0);
        assert!(made.sample_world((point + out * 1.0) * flip) < 0.0);
        assert!(hani_core::Symmetry::OFF.twins(crate::app::MIRROR_CENTRE).copies().is_empty());
        let all = hani_core::Symmetry::OFF
            .with_axis(hani_core::MirrorAxis::X, true)
            .with_axis(hani_core::MirrorAxis::Y, true)
            .with_axis(hani_core::MirrorAxis::Z, true);
        assert_eq!(all.twins(crate::app::MIRROR_CENTRE).copies().len(), 7);
        // Radial copies as well: three round Y with the three planes.
        assert_eq!(
            all.with_radial(3, hani_core::MirrorAxis::Y)
                .twins(crate::app::MIRROR_CENTRE)
                .copies()
                .len(),
            23
        );
    }

    /// One thing is in hand at a time: a brush, the stamp, or something
    /// to add. Its settings stay in range, and the panel builds whatever
    /// is in hand.
    #[test]
    fn something_to_add_is_in_hand_until_a_brush_is() {
        let mut app = app();
        {
            drop(app.adding_library());
            drop(app.place_controls());
        }
        update(&mut app, Message::Studio(crate::app::StudioMessage::StampToggled(true)));
        choose(&mut app, Insert::Shape(Form::Torus));
        assert!(app.inserting() && !app.stamping(), "the stamp stayed up");
        {
            drop(app.adding_library());
            drop(app.place_controls());
        }
        // Pressed again it is put away.
        set(&mut app, AddMessage::Chosen(None));
        assert!(!app.inserting());

        for what in [Insert::Laid, Insert::Hung, Insert::Shape(Form::Box)] {
            choose(&mut app, what);
            {
                drop(app.adding_library());
                drop(app.place_controls());
            }
            drop(app.view());
        }
        update(&mut app, Message::Brush(BrushMessage::Kind(hani_core::BrushKind::Clay)));
        assert!(!app.inserting(), "a classic brush chosen left the shape in hand");
        choose(&mut app, Insert::Laid);
        update(&mut app, Message::Studio(crate::app::StudioMessage::PresetChosen(0)));
        assert!(!app.inserting(), "a brush from the palette left the cable in hand");
        choose(&mut app, Insert::Hung);
        update(&mut app, Message::Studio(crate::app::StudioMessage::StampToggled(true)));
        assert!(!app.inserting(), "the stamp left the cable in hand");

        set(&mut app, AddMessage::BlendChanged(99.0));
        set(&mut app, AddMessage::LiftChanged(-99.0));
        set(&mut app, AddMessage::SagChanged(99.0));
        let state = &app.inserts;
        assert_eq!((state.blend, state.lift, state.sag), (BLEND_SPEC.most(), -1.0, 1.0));
        // Not a number is nothing.
        set(&mut app, AddMessage::BlendChanged(f32::NAN));
        set(&mut app, AddMessage::LiftChanged(f32::NAN));
        set(&mut app, AddMessage::SagChanged(f32::NAN));
        let state = &app.inserts;
        assert_eq!((state.blend, state.lift, state.sag), (0.0, 0.0, 0.0));
    }

    /// The brushes that add are brushes on the palette: taken up from it
    /// they are set up as it says, the one in hand is lit, one made on the
    /// PLACE can be kept under a name and comes back, and a copy of a
    /// body, which is a document's, cannot be kept.
    #[test]
    fn a_brush_that_adds_is_a_brush_on_the_palette() {
        let mut app = app();
        let on_the_palette = |app: &Hani, name: &str| {
            let palette = app.studio.presets.palette();
            palette
                .iter()
                .position(|(preset, _)| preset.name == name)
                .unwrap_or_else(|| panic!("no brush called {name}"))
        };
        let take = |app: &mut Hani, name: &str| {
            let index = on_the_palette(app, name);
            update(app, Message::Studio(StudioMessage::PresetChosen(index)));
        };
        take(&mut app, "Pipe");
        assert_eq!(app.inserts.what, Some(Insert::Laid));
        let state = &app.inserts;
        assert_eq!((state.start, state.end, state.lift), (End::Flange, End::Flange, 1.0));
        assert_eq!(app.live_brush_name(), "PIPE");
        assert_eq!(app.status, "brush: Pipe");
        // A shape has no ends, and taking one up leaves the cable's ends
        // as they were for the next cable.
        // Knob, a ball held off by 0.8, went into Simple shapes with the
        // other shapes (issue 218), whose middle is on the surface.
        take(&mut app, "Simple shapes");
        assert_eq!(app.inserts.what, Some(Insert::Shape(Form::Ball)));
        assert_eq!((app.inserts.start, app.inserts.lift), (End::Flange, 0.0));
        assert_eq!(app.live_brush_name(), "SIMPLE SHAPES");
        // An ordinary brush puts it away.
        take(&mut app, "Clay");
        assert!(!app.inserting());

        // Chosen in MODELS and set up by hand: none of the
        // palette's until it is one of them.
        choose(&mut app, Insert::Shape(Form::Ball));
        set(&mut app, AddMessage::LiftChanged(0.35));
        assert_eq!(app.live_brush_name(), "INSERT: BALL");
        set(&mut app, AddMessage::LiftChanged(0.0));
        assert_eq!(app.live_brush_name(), "SIMPLE SHAPES");
        // With another of its shapes in hand, it is still that brush.
        choose(&mut app, Insert::Shape(Form::Cone));
        assert_eq!(app.live_brush_name(), "SIMPLE SHAPES");

        // Made by hand and kept: it comes back as it was made.
        choose(&mut app, Insert::Hung);
        set(&mut app, AddMessage::SagChanged(0.4));
        set(&mut app, AddMessage::SeparateToggled(true));
        set(&mut app, AddMessage::StartChosen(End::Ball));
        set(&mut app, AddMessage::EndChosen(End::Collar));
        update(&mut app, Message::Brush(BrushMessage::Radius(1.25)));
        update(&mut app, Message::Studio(StudioMessage::PresetNamed("Washing line".to_string())));
        update(&mut app, Message::Studio(StudioMessage::PresetSaved));
        assert_eq!(app.status, "brush kept: Washing line");
        take(&mut app, "Draw");
        update(&mut app, Message::Brush(BrushMessage::Radius(4.0)));
        take(&mut app, "Washing line");
        let state = &app.inserts;
        assert_eq!(state.what, Some(Insert::Hung));
        // Kept and taken up again in Sculpt, where what is added is baked
        // in whatever the brush was kept as: the mode says.
        assert_eq!((state.sag, state.separate), (0.4, false));
        assert_eq!((state.start, state.end), (End::Ball, End::Collar));
        assert_eq!(app.brush.radius, 1.25, "the cable's thickness was not kept");
        assert_eq!(app.live_brush_name(), "WASHING LINE");
        {
            drop(app.adding_library());
            drop(app.place_controls());
        }
        drop(app.palette_blocks());

        // A copy of a body is this document's, and no brush can say which.
        let body = app.doc.active();
        choose(&mut app, Insert::Body(body));
        let kept = app.studio.presets.list.len();
        update(&mut app, Message::Studio(StudioMessage::PresetNamed("My body".to_string())));
        update(&mut app, Message::Studio(StudioMessage::PresetSaved));
        assert!(app.status.starts_with("a copy of a body cannot be kept"), "{}", app.status);
        assert_eq!(app.studio.presets.list.len(), kept);
        assert_eq!(app.live_brush_name(), "INSERT: BODY 1");
    }
}
