// SPDX-License-Identifier: AGPL-3.0-only

//! The brushes: a brush as it is set up, kept under a name.
//!
//! A brush is its settings: what it does
//! to the surface, as amounts of the five things a brush can do
//! ([`Actions`]); the cross-section of its stroke ([`Profile`]); how big
//! and how hard, when the brush says; and how it is led (a lazy stroke,
//! size from pressure) or that it is a stamp. A [`Preset`] is all of that
//! under a name, and the palette on the panel is a list of them.
//!
//! # The brushes that come with the application
//!
//! [`core()`]. Draw, Clay, Inflate, Smooth and Flatten are upstream's, each
//! as the settings it is, and the rest cost only their settings: a true
//! pinch is Pinch and turned round is Widen, a levelling brush that only
//! cuts is Scrape, a push and upstream's pinch is Crease. Upstream's Pinch
//! is not on the palette any more: see `core`. They cannot be forgotten. One can
//! be changed, by *Save* (`app/keeping.rs`), and the changed one then
//! stands where it stood; forgetting that puts the first back.
//!
//! # The files
//!
//! A brush a user keeps is one file, `<name>.brush`, in the `brushes`
//! directory of the DATA directory ([`crate::paths::data_file`]): a brush
//! is something its user made and might hand to somebody else, which is
//! what that directory is for, and one file a brush is what makes handing
//! one over a matter of copying a file. A file somebody else made is
//! dropped into the directory and is there the next time the application
//! starts.
//!
//! The shape is the flat `key = value` one `filaments.conf` and
//! `printer.conf` use ([`crate::paths::entries`]). A line is a brush: its
//! name, and after the `=` its settings as `key:value` pairs with commas
//! between them.
//!
//! ```text
//! format = 1
//! Fine crease = brush:Draw, push:-0.6, pinch:1, size:1.5, strength:0.3, lazy:12
//! Scrape = brush:Clay, plane:-0.15, side:Cut
//! Rivet row = brush:Draw, size:1, stamp:Rivet, along:1.5
//! Stitches = brush:Draw, tip:Bar, buildup:off, dabs:1, size:1.5, strength:0.6
//! Hide = brush:Clay, pattern:Scales, feature:2, depth:0.7
//! Pipe = brush:Draw, add:Cable, join:3, lift:1, start:Flange, end:Flange
//! ```
//!
//! `brush:` names the classic brush the settings start from, and the
//! amounts after it (`push`, `inflate`, `pinch`, `smooth`, `level`, and for
//! a brush that levels `plane` and `side`) are what differs from it. So a
//! line that says only `brush:Clay` is Clay, and a line with no `size` or
//! `strength` is a brush that leaves those as they are in hand.
//!
//! A file may hold more than one line, and each is a brush: a pack.
//!
//! **A setting this module cannot make sense of is left at its default and
//! the rest of the line is kept**, and a number out of range is brought
//! into it. The file is the user's to edit by hand, and the failure worth
//! avoiding is a typo in one setting throwing away a brush, or a typed
//! `size:900` costing a second a stamp.
//!
//! A file whose first line of settings is not `format = 1` is of another
//! version, or no brush file: it is not read, the status line says so, and it
//! is not written over.
//!
//! # What a brush does not hold
//!
//! * **A stamp picture's file.** A brush kept with one of the user's own
//!   pictures names it, and the picture is kept beside the brushes, as a
//!   map is (`app/brush_pictures.rs`). The pictures that come with the
//!   application are held by name too. Only a brush written by hand says
//!   "the picture in hand".
//! * **The paint brush's colour and touch**, which belong to the paint
//!   rack.

use crate::ui::Spec;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use contracts::debug_ensures;
use hani_core::brush::alpha::BuiltIn;
use hani_core::brush::compound::{Actions, Profile, Shape, Side};
use hani_core::solid::{BuiltInMap, End, Form};
use hani_core::{BrushKind, Pattern, PatternKind};

use super::adding::{BLEND_SPEC, DEFAULT_BLEND, Kind, LIFT_SPEC, MAP, MODELS, SAG_SPEC, Setup};
use super::brush_setup::{BrushSetup, settled_pattern};
use super::maps::MapOf;
use super::models::{MOST_MODELS, Model, SIMPLE_SHAPES, simple_shapes};
use super::pattern_controls::{DEPTH_SPEC, KEPT_FEATURE_SPEC};
use super::status::Status;
use super::studio::{
    ALONG_SPEC, HEIGHT_SPEC, HOW_MUCH_SPEC, LAZY_SPEC, OUT_OR_IN_SPEC, PLATEAU_SPEC, SIZE_SPEC,
};
use super::{MIN_RADIUS_MM, MIN_STRENGTH, most_strength};
use crate::paths::Places;

mod new_name;
pub(super) use new_name::Arriving;

/// The directory the brushes are in, under the data directory.
const DIRECTORY: &str = "brushes";

/// What a brush's file is called after its name.
const EXTENSION: &str = "brush";

/// The most brushes of a user's own kept. The panel shows them all, two to
/// a row, under the ones that come with the application.
pub(super) const MAX_PRESETS: usize = 24;

/// The longest a brush's name may be, in characters: what fits a button.
pub(super) const LONGEST_NAME: usize = 24;

/// The biggest brush a preset may ask for, in millimetres. The application
/// brings it down further to what the document's voxel size allows when
/// the preset is chosen; this only keeps the number sane.
const BIGGEST_MM: f32 = 100.0;

/// The picture a preset takes up, as its stamp or across its tip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum StampOf {
    /// One of the pictures that come with the application.
    BuiltIn(BuiltIn),
    /// Whichever picture is in hand when the preset is chosen.
    InHand,
    /// One of the user's own, kept by name. See `app/brush_pictures.rs`.
    Own(super::maps::MapName),
}

/// A brush as it is set up.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Preset {
    pub name: String,
    /// The classic brush this one goes by: its key and whose numbers are
    /// its own. For a brush with amounts of its own it is their
    /// [`Actions::family`]. Whether Ctrl turns it round is what the amounts
    /// say ([`Actions::is_directional`]).
    pub kind: BrushKind,
    /// What it does and how its stroke goes. A brush has amounts of its own
    /// or the stamp and not both, and only a brush on the field lays one
    /// layer or is set down in dabs: the stamp has `along`.
    pub setup: BrushSetup,
    /// The cross-section of its stroke.
    pub profile: Profile,
    /// How big, or nothing for a brush that leaves the size in hand.
    pub size_mm: Option<f32>,
    /// How hard, or nothing for a brush that takes up the strength its
    /// family was last used at.
    pub strength: Option<f32>,
    /// The stamp, and how tall it is as a share of half its width. A brush
    /// has amounts of its own or the stamp and not both: the stamp wins.
    pub stamp: Option<(StampOf, f32)>,
    /// How far apart the stamp is laid along a drag, in stamp widths, or
    /// nothing for one stamp sized by the drag. Nothing without a stamp.
    pub along: f32,
    /// A picture across the tip of a brush on the field: one more factor
    /// on what each stamp does, laid out along the stroke. Nothing for the
    /// stamp, which is a picture already, and for the two classic brushes
    /// that are not brushes on the field.
    pub tip: Option<StampOf>,
    /// A brush that adds (a shape, a cable) and does not move the surface
    /// that is there: `app/adding.rs`. With one of these the brush is
    /// nothing else: no amounts, no stamp, no tip, no lead.
    pub add: Option<Setup>,
    /// The models of an insert brush, in the order they are shown, one of
    /// them in hand in `add` (or none, for a brush with none yet):
    /// `app/insert_brushes.rs`. Empty for every other brush. A brush that
    /// names one of the five shapes and no models holds those five, which
    /// is what *Simple shapes* is.
    pub models: Vec<Model>,
}

/// The amounts a line of the file may give, in the order
/// [`Preset::amounts`] has them.
const AMOUNTS: [&str; 7] = ["push", "inflate", "pinch", "smooth", "level", "plane", "gather"];

impl Preset {
    /// The classic Draw brush, under `name`, at whatever size and strength
    /// are in hand.
    pub fn plain(name: &str) -> Self {
        Self {
            name: name.to_string(),
            kind: BrushKind::Draw,
            setup: BrushSetup::default(),
            profile: Profile::default(),
            size_mm: None,
            strength: None,
            stamp: None,
            along: 0.0,
            tip: None,
            add: None,
            models: Vec::new(),
        }
    }

    /// `self` with `change` made to its setup.
    fn with(mut self, change: impl FnOnce(&mut BrushSetup)) -> Self {
        change(&mut self.setup);
        self
    }

    /// A brush that adds, under `name`.
    fn adding(name: &str, setup: Setup) -> Self {
        Self { add: Some(setup), ..Self::plain(name) }.settled()
    }

    /// An insert brush of the user's own with no models yet, joined
    /// as [`DEFAULT_BLEND`] says and with its middle on the surface: *New
    /// insert brush*. See
    /// `app/insert_brushes.rs`.
    pub(super) fn insert_brush(name: &str) -> Self {
        Self::adding(name, Setup { blend: DEFAULT_BLEND, ..Setup::plain(Kind::Nothing) })
    }

    /// The classic brush of `kind`, under `name`.
    fn classic(name: &str, kind: BrushKind) -> Self {
        Self { kind, ..Self::plain(name) }
    }

    /// A brush that does `actions`, under `name`.
    fn doing(name: &str, actions: Actions) -> Self {
        Self::plain(name).with(|setup| setup.custom = Some(actions)).settled()
    }

    /// This preset with the things a preset keeps true of itself made
    /// true. See [`Preset::is_settled`].
    #[debug_ensures(ret.is_settled(), "what is settled is settled")]
    pub fn settled(mut self) -> Self {
        if let Some(mut setup) = self.add {
            // An insert brush's models, and one of them in hand.
            let models = settled_models(setup.what, std::mem::take(&mut self.models));
            if setup.what.is_model() {
                setup.what = in_hand(setup.what, &models);
            }
            // A brush that adds is that and nothing else. Its size is the
            // thickness of a cable, and stays.
            return Self {
                add: Some(setup.settled()),
                size_mm: self.size_mm,
                models,
                ..Self::plain(&self.name)
            };
        }
        self.models.clear();
        if self.stamp.is_some() {
            self.setup.custom = None;
            self.tip = None;
        } else {
            self.along = 0.0;
        }
        if self.stamp.is_some() || (self.setup.custom.is_none() && Actions::of(self.kind).is_none())
        {
            self.tip = None;
            self.setup.build_up = true;
            self.setup.dabs = 0.0;
        }
        self.setup.pattern = if self.reads_a_pattern() {
            settled_pattern(self.setup.pattern)
        } else {
            Pattern::default()
        };
        self.setup.dabs =
            if self.setup.dabs > 0.0 { ALONG_SPEC.held(self.setup.dabs) } else { 0.0 };
        if let Some(actions) = self.setup.custom {
            let mut actions = actions.legal();
            // A plane nothing is levelled to is no setting at all, and two
            // brushes that differ only in one are the same brush.
            if actions.level == 0.0 {
                actions.plane = 0.0;
                actions.side = Side::Both;
            }
            self.kind = actions.family();
            self.setup.custom = (Actions::of(self.kind) != Some(actions)).then_some(actions);
        }
        self.strength = self.strength.map(|strength| strength.min(most_strength(self.kind)));
        self.profile.plateau = PLATEAU_SPEC.held(self.profile.plateau);
        self
    }

    /// Whether its strokes read a surface pattern, as `ToolInHand::reads`
    /// has it: a brush on the field and the paint brush do, and Move, a
    /// stamp and a brush that adds do not.
    fn reads_a_pattern(&self) -> bool {
        self.stamp.is_none() && self.add.is_none() && self.kind != BrushKind::Move
    }

    /// Whether the preset is one [`Preset::settled`] would leave alone:
    ///
    /// * amounts of its own are legal, are not just what its classic brush
    ///   does, and have that brush as their family;
    /// * a stamp has no amounts of its own, and only a stamp is in a row;
    /// * only a brush on the field has a picture across its tip, lays one
    ///   layer, or is set down in dabs, and dabs are a width apart or so;
    /// * only a brush that reads a pattern has one, its numbers within what
    ///   one can have;
    /// * the plateau is within what a profile can have;
    /// * a brush that adds is nothing else, and its setup is settled.
    ///
    /// Two presets that are the same brush are then equal, which is what
    /// the palette lights its buttons by.
    pub fn is_settled(&self) -> bool {
        let amounts = self.setup.custom.is_none_or(|actions| {
            actions.is_legal()
                && actions.family() == self.kind
                && Actions::of(self.kind) != Some(actions)
                && (actions.level != 0.0 || (actions.plane == 0.0 && actions.side == Side::Both))
        });
        let stamp =
            if self.stamp.is_some() { self.setup.custom.is_none() } else { self.along == 0.0 };
        let on_the_field = self.stamp.is_none()
            && (self.setup.custom.is_some() || Actions::of(self.kind).is_some());
        let tip =
            on_the_field || (self.tip.is_none() && self.setup.build_up && self.setup.dabs == 0.0);
        let dabs = self.setup.dabs == 0.0 || ALONG_SPEC.range().contains(&self.setup.dabs);
        let adds = match self.add {
            None => self.models.is_empty(),
            Some(setup) => {
                setup == setup.settled()
                    && settled_models(setup.what, self.models.clone()) == self.models
                    && (!setup.what.is_model() || in_hand(setup.what, &self.models) == setup.what)
                    && *self
                        == Self {
                            add: self.add,
                            size_mm: self.size_mm,
                            models: self.models.clone(),
                            ..Self::plain(&self.name)
                        }
            }
        };
        let pattern = self.setup.pattern
            == if self.reads_a_pattern() {
                settled_pattern(self.setup.pattern)
            } else {
                Pattern::default()
            };
        amounts
            && stamp
            && pattern
            && tip
            && dabs
            && adds
            && PLATEAU_SPEC.range().contains(&self.profile.plateau)
    }

    /// Whether the brush in hand, as the preset `now`, is this brush: the
    /// same in everything but the name, and in the size and the strength
    /// only where this brush says what they are.
    pub fn is(&self, now: &Preset) -> bool {
        self.kind == now.kind
            && self.setup == now.setup
            && self.profile == now.profile
            && self.size_mm.is_none_or(|size| Some(size) == now.size_mm)
            && self.strength.is_none_or(|strength| Some(strength) == now.strength)
            && self.stamp == now.stamp
            && self.along == now.along
            && self.tip == now.tip
            && self.adds_as(now)
    }

    /// Whether this brush adds what `now` adds. **Which of an insert
    /// brush's models is in hand is a choice within the brush, and not a
    /// change of it**: with the third gear of *Gears* in hand, the brush in
    /// hand is still *Gears*, lit on the palette and not "changed".
    fn adds_as(&self, now: &Preset) -> bool {
        // Baked in or a body of its own is the mode's to say and not the
        // brush's (`app/workspace.rs`), so it is not asked about.
        let mine = self
            .add
            .zip(now.add)
            .map_or(self.add, |(mine, theirs)| Some(Setup { separate: theirs.separate, ..mine }));
        match (mine, now.add) {
            (Some(mine), Some(theirs))
                if mine.what.is_model()
                    && theirs.what.is_model()
                    && !self.models.is_empty()
                    && self.models == now.models =>
            {
                Setup { what: theirs.what, ..mine } == theirs
            }
            (mine, theirs) => mine == theirs && self.models == now.models,
        }
    }

    /// The amounts, in the order of [`AMOUNTS`].
    fn amounts(actions: &Actions) -> [f32; 7] {
        [
            actions.push,
            actions.inflate,
            actions.pinch,
            actions.smooth,
            actions.level,
            actions.plane,
            actions.gather,
        ]
    }

    /// What the brush is, apart from what it is called: two brushes with
    /// the same key are the same brush under two names. Its picture is
    /// kept by this (`app/swatch.rs`).
    pub fn key(&self) -> String {
        self.settings()
    }

    /// The settings half of a line of the file.
    fn settings(&self) -> String {
        let mut fields = vec![format!("brush:{}", self.kind.label())];
        if let (Some(actions), Some(classic)) = (self.setup.custom, Actions::of(self.kind)) {
            // What differs from the classic brush the line names.
            let (mine, its) = (Self::amounts(&actions), Self::amounts(&classic));
            for (index, key) in AMOUNTS.into_iter().enumerate() {
                if mine[index] != its[index] {
                    fields.push(format!("{key}:{}", mine[index]));
                }
            }
            if actions.side != classic.side {
                fields.push(format!("side:{}", actions.side.label()));
            }
        }
        fields.push(format!("falloff:{}", self.profile.shape.label()));
        if self.profile.plateau > 0.0 {
            fields.push(format!("plateau:{}", self.profile.plateau));
        }
        if let Some(size) = self.size_mm {
            fields.push(format!("size:{size}"));
        }
        if let Some(strength) = self.strength {
            fields.push(format!("strength:{strength}"));
        }
        let pictured = |picture: StampOf| match picture {
            StampOf::BuiltIn(kind) => kind.label().to_string(),
            StampOf::InHand => IN_HAND.to_string(),
            StampOf::Own(name) => name.as_str().to_string(),
        };
        if let Some(tip) = self.tip {
            fields.push(format!("tip:{}", pictured(tip)));
        }
        if let Some(setup) = self.add {
            // An insert brush of the user's own lists its models, and the
            // one in hand when it was kept where that is not the first.
            // *Simple shapes*, and a brush from before insert brushes held
            // models, says which of the five shapes, as it always did.
            if setup.what.is_model() && self.models != simple_shapes() {
                fields.push(format!("add:{MODELS}"));
                for model in &self.models {
                    fields.push(format!("model:{}", model.label()));
                }
                if let Some(hand) = Model::of_kind(setup.what)
                    && self.models.first() != Some(&hand)
                {
                    fields.push(format!("hand:{}", hand.label()));
                }
            } else {
                fields.push(format!("add:{}", setup.what.label()));
            }
            if let Kind::Map(map) = setup.what {
                fields.push(format!("map:{}", map.label()));
            }
            if setup.separate {
                fields.push(format!("as:{BODY}"));
            }
            if setup.blend > 0.0 {
                fields.push(format!("join:{}", setup.blend));
            }
            if setup.lift != 0.0 {
                fields.push(format!("lift:{}", setup.lift));
            }
            if setup.turn != glam::Quat::IDENTITY {
                let [x, y, z, w] = setup.turn.to_array();
                fields.push(format!("turn:{x} {y} {z} {w}"));
            }
            if setup.start != End::Round {
                fields.push(format!("start:{}", setup.start.label()));
            }
            if setup.end != End::Round {
                fields.push(format!("end:{}", setup.end.label()));
            }
            if setup.sag > 0.0 {
                fields.push(format!("sag:{}", setup.sag));
            }
        }
        if !self.setup.build_up {
            fields.push(format!("buildup:{OFF}"));
        }
        if self.setup.dabs > 0.0 {
            fields.push(format!("dabs:{}", self.setup.dabs));
        }
        if let Some((stamp, height)) = self.stamp {
            let picture = pictured(stamp);
            fields.push(format!("stamp:{picture}"));
            fields.push(format!("height:{height}"));
            if self.along > 0.0 {
                fields.push(format!("along:{}", self.along));
            }
        }
        if self.setup.lazy_px > 0.0 {
            fields.push(format!("lazy:{}", self.setup.lazy_px));
        }
        if self.setup.size_from_pressure > 0.0 {
            fields.push(format!("pressure:{}", self.setup.size_from_pressure));
        }
        let Pattern { kind, scale_mm, depth } = self.setup.pattern;
        if kind != PatternKind::None {
            fields.push(format!("pattern:{}", kind.label()));
            fields.push(format!("feature:{scale_mm}"));
            fields.push(format!("depth:{depth}"));
        }
        fields.join(", ")
    }

    /// Take the settings on a line of the file, each one that makes sense.
    fn take(mut self, settings: &str) -> Self {
        // The stamp's height may come before the stamp, and an amount
        // before the brush it is an amount of, on a line somebody wrote by
        // hand: both are kept until the whole line has been read.
        let mut height = None;
        // What a brush that adds is set up as, if the line turns out to
        // name one: its settings may come before the `add` that makes them
        // mean anything.
        let mut add = Adding::default();
        let mut amounts: [Option<f32>; 7] = [None; 7];
        let mut side = None;
        for field in settings.split(',') {
            let Some((key, value)) = field.split_once(':') else {
                continue;
            };
            let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
            let named = |label: &str| label.eq_ignore_ascii_case(value);
            let number = |spec: Spec| {
                value
                    .parse::<f32>()
                    .ok()
                    .filter(|number| number.is_finite())
                    .map(|number| spec.held(number))
            };
            match key.as_str() {
                "brush" => {
                    if let Some(kind) = BrushKind::ALL.into_iter().find(|kind| named(kind.label()))
                    {
                        self.kind = kind;
                    }
                }
                "push" | "inflate" | "pinch" | "plane" | "gather" => {
                    let index = AMOUNTS.iter().position(|amount| *amount == key);
                    if let (Some(index), Some(amount)) = (index, number(OUT_OR_IN_SPEC)) {
                        amounts[index] = Some(amount);
                    }
                }
                "smooth" | "level" => {
                    let index = AMOUNTS.iter().position(|amount| *amount == key);
                    if let (Some(index), Some(amount)) = (index, number(HOW_MUCH_SPEC)) {
                        amounts[index] = Some(amount);
                    }
                }
                "side" => side = Side::ALL.into_iter().find(|side| named(side.label())).or(side),
                "size" => {
                    self.size_mm =
                        number(Spec::millimetres(MIN_RADIUS_MM..=BIGGEST_MM)).or(self.size_mm)
                }
                "strength" => {
                    self.strength = number(Spec::share(MIN_STRENGTH..=f32::MAX)).or(self.strength);
                }
                "falloff" => {
                    if let Some(shape) = Shape::ALL.into_iter().find(|shape| named(shape.label())) {
                        self.profile.shape = shape;
                    }
                }
                "plateau" => {
                    if let Some(plateau) = number(PLATEAU_SPEC) {
                        self.profile.plateau = plateau;
                    }
                }
                "stamp" | "tip" => {
                    let picture = if named(IN_HAND) {
                        Some(StampOf::InHand)
                    } else {
                        BuiltIn::ALL
                            .into_iter()
                            .find(|kind| named(kind.label()))
                            .map(StampOf::BuiltIn)
                            // Any other name is one of the user's own
                            // pictures, if it is one exactly as written:
                            // a name tidied on the way in would be written
                            // back as another. See `app/brush_pictures.rs`.
                            .or_else(|| {
                                super::brush_pictures::name_for(value)
                                    .ok()
                                    .filter(|name| name.as_str() == value)
                                    .map(StampOf::Own)
                            })
                    };
                    match picture {
                        Some(picture) if key == "stamp" => {
                            self.stamp = Some((picture, DEFAULT_HEIGHT));
                        }
                        Some(picture) => self.tip = Some(picture),
                        None => {}
                    }
                }
                "add" => {
                    if let Some(what) = Kind::kept().find(|kind| named(kind.label())) {
                        add.what = Some(what);
                        add.mapped = false;
                    } else if named(MAP) {
                        add.mapped = true;
                    } else if named(MODELS) {
                        add.what = Some(Kind::Nothing);
                        add.mapped = false;
                    }
                }
                // One of an insert brush's models, in the order they are
                // shown. See `app/insert_brushes.rs`.
                "model" => add.models.extend(Model::named(value)),
                // Which of them was in hand when it was kept.
                "hand" => add.hand = Model::named(value).or(add.hand),
                // Which map, for a brush that stamps one. Read whichever
                // side of `add:Map` it is on.
                "map" => add.map = MapOf::named(value).or(add.map),
                "as" => add.separate = named(BODY) || (add.separate && !named("baked")),
                "join" => add.blend = number(BLEND_SPEC).unwrap_or(add.blend),
                "lift" => add.lift = number(LIFT_SPEC).unwrap_or(add.lift),
                "sag" => add.sag = number(SAG_SPEC).unwrap_or(add.sag),
                // Which way up a shape goes on: four numbers, a rotation.
                // See `app/insert_turn.rs`.
                "turn" => {
                    let numbers: Vec<f32> =
                        value.split_whitespace().filter_map(|word| word.parse().ok()).collect();
                    if let [x, y, z, w] = numbers[..]
                        && [x, y, z, w].iter().all(|number| number.is_finite())
                    {
                        add.turn = Some(glam::Quat::from_xyzw(x, y, z, w));
                    }
                }
                "start" | "end" => {
                    if let Some(end) = End::ALL.into_iter().find(|end| named(end.label())) {
                        if key == "start" { add.start = end } else { add.end = end }
                    }
                }
                "buildup" => {
                    if named(OFF) {
                        self.setup.build_up = false;
                    } else if named("on") {
                        self.setup.build_up = true;
                    }
                }
                "dabs" => {
                    if let Some(widths) = number(ALONG_SPEC) {
                        self.setup.dabs = widths;
                    }
                }
                "height" => height = number(HEIGHT_SPEC).or(height),
                "along" => {
                    if let Some(widths) = number(ALONG_SPEC) {
                        self.along = widths;
                    }
                }
                "lazy" => {
                    if let Some(pixels) = number(LAZY_SPEC) {
                        self.setup.lazy_px = pixels;
                    }
                }
                "pressure" => {
                    if let Some(share) = number(SIZE_SPEC) {
                        self.setup.size_from_pressure = share;
                    }
                }
                "pattern" => {
                    let kind = PatternKind::ALL.into_iter().find(|kind| named(kind.label()));
                    let pattern = &mut self.setup.pattern;
                    pattern.kind = kind.unwrap_or(pattern.kind);
                }
                "feature" => {
                    if let Some(scale_mm) = number(KEPT_FEATURE_SPEC) {
                        self.setup.pattern.scale_mm = scale_mm;
                    }
                }
                "depth" => {
                    if let Some(depth) = number(DEPTH_SPEC) {
                        self.setup.pattern.depth = depth;
                    }
                }
                _ => {}
            }
        }
        if let (Some((stamp, _)), Some(height)) = (self.stamp, height) {
            self.stamp = Some((stamp, height));
        }
        // A brush that stamps a map and does not say which stamps nothing.
        if add.mapped {
            add.what = add.map.map(Kind::Map);
        }
        // An insert brush of the user's own says which it had in hand
        // apart, with `hand:`.
        if add.what == Some(Kind::Nothing)
            && let Some(hand) = add.hand
        {
            add.what = Some(hand.kind());
        }
        if let Some(what) = add.what {
            self.add = Some(
                Setup {
                    separate: add.separate,
                    blend: add.blend,
                    lift: add.lift,
                    start: add.start,
                    end: add.end,
                    sag: add.sag,
                    turn: add.turn.unwrap_or(glam::Quat::IDENTITY),
                    ..Setup::plain(what)
                }
                .settled(),
            );
            self.models = add.models;
        }
        // The amounts, laid over what the brush the line names does. A
        // line that names one of the two that do nothing to the field and
        // then gives amounts is a brush of those amounts.
        if side.is_some() || amounts.iter().any(Option::is_some) {
            let mut actions = Actions::of(self.kind).unwrap_or_default();
            let [push, inflate, pinch, smooth, level, plane, gather] = amounts;
            actions.gather = gather.unwrap_or(actions.gather);
            actions.push = push.unwrap_or(actions.push);
            actions.inflate = inflate.unwrap_or(actions.inflate);
            actions.pinch = pinch.unwrap_or(actions.pinch);
            actions.smooth = smooth.unwrap_or(actions.smooth);
            actions.level = level.unwrap_or(actions.level);
            actions.plane = plane.unwrap_or(actions.plane);
            actions.side = side.unwrap_or(actions.side);
            self.setup.custom = Some(actions);
        }
        self.settled()
    }

    /// The brush's line of a file.
    pub(super) fn line(&self) -> String {
        format!("{} = {}\n", self.name, self.settings())
    }
}

/// Amounts as a brush holds them: the classic brush they go by, and the
/// amounts themselves where they are not just what that brush does.
pub(super) fn held(actions: Actions) -> (BrushKind, Option<Actions>) {
    let preset = Preset::doing("", actions);
    (preset.kind, preset.setup.custom)
}

/// How a preset's line says what is added is a body of its own:
/// `as:body`.
const BODY: &str = "body";

/// The settings of a brush that adds, as a line gives them, before it is
/// known whether the line names one.
#[derive(Default)]
struct Adding {
    what: Option<Kind>,
    /// The line says `add:Map`, and which map if it has said.
    mapped: bool,
    map: Option<MapOf>,
    separate: bool,
    blend: f32,
    lift: f32,
    start: End,
    end: End,
    sag: f32,
    turn: Option<glam::Quat>,
    /// The `model:`s of an insert brush, and its `hand:`.
    models: Vec<Model>,
    hand: Option<Model>,
}

/// An insert brush's models as a brush keeps them, for what it has in
/// hand: each once, in the order first given, no more than
/// [`MOST_MODELS`]; the five shapes that come with the application for a
/// brush that names one of them and gives no models, which is how a brush
/// from before insert brushes held models reads, and is *Simple shapes*;
/// and none for any brush that does not hold models.
#[debug_ensures(ret.len() <= MOST_MODELS)]
#[debug_ensures(!what.is_model() -> ret.is_empty())]
pub(super) fn settled_models(what: Kind, models: Vec<Model>) -> Vec<Model> {
    if !what.is_model() {
        return Vec::new();
    }
    let mut kept: Vec<Model> = Vec::with_capacity(models.len());
    for model in models {
        if !kept.contains(&model) && kept.len() < MOST_MODELS {
            kept.push(model);
        }
    }
    if kept.is_empty() && matches!(what, Kind::Shape(_)) {
        return simple_shapes();
    }
    kept
}

/// What an insert brush has in hand of `models`, given that `what` was
/// asked for: it, if it is one of them, and otherwise the first of them,
/// or none when there are none.
#[debug_ensures(Model::of_kind(ret).is_none_or(|model| models.contains(&model)))]
#[debug_ensures(models.is_empty() == (ret == Kind::Nothing))]
pub(super) fn in_hand(what: Kind, models: &[Model]) -> Kind {
    match Model::of_kind(what) {
        Some(model) if models.contains(&model) => what,
        _ => models.first().map_or(Kind::Nothing, |model| model.kind()),
    }
}

/// How a preset's line says a brush lays one layer: `buildup:off`.
const OFF: &str = "off";

/// How a preset's line says "the stamp, with the picture in hand".
pub(super) const IN_HAND: &str = "picture";

/// How tall a stamp is when a line names one and gives no height: what the
/// studio block starts at.
const DEFAULT_HEIGHT: f32 = 0.35;

/// A name as the file can hold it and a button can show it, or `None` when
/// nothing is left of it.
///
/// A name is the key of a line, so it cannot hold an `=` or a line end, and
/// a line that starts with `#` is a comment. Those characters are dropped
/// and not refused: a name typed with one in is still clearly a name.
pub(super) fn named(name: &str) -> Option<String> {
    let kept: String = name
        .chars()
        .filter(|character| !character.is_control() && !matches!(character, '=' | '#'))
        .collect();
    let kept: String = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    let kept: String = kept.chars().take(LONGEST_NAME).collect();
    let kept = kept.trim_end().to_string();
    (!kept.is_empty()).then_some(kept)
}

/// The brushes that come with the application, in the order the palette
/// shows them, three to a row.
///
/// The first seven are upstream's six and the one upstream's Pinch turns
/// into under the invert key. Every one of them is a brush on the field or
/// a stamp, and none says how big it is unless being that size is the
/// point of it.
pub(super) fn core() -> &'static [Preset] {
    static CORE: LazyLock<Vec<Preset>> = LazyLock::new(|| {
        let nothing = Actions::default();
        // One of a kind, held this far off the surface, joined as
        // `DEFAULT_BLEND` says.
        let joined =
            |what: Kind, lift: f32| Setup { blend: DEFAULT_BLEND, lift, ..Setup::plain(what) };
        let stamp = |name: &str, picture: BuiltIn| Preset {
            stamp: Some((StampOf::BuiltIn(picture), DEFAULT_HEIGHT)),
            ..Preset::plain(name)
        };
        let made = vec![
            Preset::classic("Draw", BrushKind::Draw),
            Preset::classic("Clay", BrushKind::Clay),
            Preset::classic("Inflate", BrushKind::Inflate),
            // A true pinch and its opposite: a ridge under the stroke is
            // narrower, or wider, and as tall. `Actions::gather`. They were
            // Gather and Spread until 2026-11-26, when the maintainer, who
            // found Gather to be ZBrush's classic pinch, asked for these
            // names. Upstream's Pinch, which stood here, came off the
            // palette then: it reads the field a fixed step nearer the
            // brush's axis, so a ridge keeps its top and comes out BROADER
            // with steeper sides, which is not what the name promises and
            // not something the other brushes cannot do better. Its action
            // stays, for Crease and Wear down.
            Preset::doing("Pinch", Actions::GATHER),
            Preset::doing("Widen", Actions { gather: -1.0, ..nothing }),
            // Inflate turned round: the surface shrinks along its own
            // normals. Added when Pinch's old place on the palette came
            // free, so that the group still fills its rows.
            Preset::doing("Deflate", Actions { inflate: -1.0, ..nothing }),
            // Upstream's pinch turned round, by what it does: it reads the
            // field from further off the brush's axis, and what stands
            // under the brush is worn away. It was called Spread here
            // until the brush pictures showed what it did.
            Preset::doing("Wear down", Actions { pinch: -1.0, ..nothing }),
            // A push and a gather: a ridge with an edge on it, as Crease
            // is a groove with one.
            Preset::doing("Ridge", Actions { push: 0.6, gather: 1.0, ..nothing }),
            Preset::classic("Smooth", BrushKind::Smooth),
            Preset::classic("Flatten", BrushKind::Flatten),
            // Cuts down to a plane held a little under the surface and
            // fills nothing: Clay turned over, and shallower. The plane
            // has to be under the surface for there to be anything to
            // cut: nothing stands proud of a plane that touches a ball.
            Preset::doing(
                "Scrape",
                Actions { level: 1.0, plane: SCRAPE_DEPTH, side: Side::Cut, ..nothing },
            ),
            // Fills up to the plane through the surface under the brush
            // and takes nothing off: a hollow filled, a facet built.
            Preset::doing("Fill", Actions { level: 1.0, side: Side::Fill, ..nothing }),
            // Levels and smooths at once: a face brought flat and clean.
            Preset::doing("Polish", Actions { smooth: 0.5, level: 0.5, ..nothing }),
            Preset::doing("Crease", Actions::CREASE),
            // A stroke with the cross-section of a ball: a bead of weld.
            Preset {
                profile: Profile { shape: Shape::Round, plateau: 0.0 },
                ..Preset::plain("Bead")
            },
            // A stroke flat across most of its width: a strap, a step.
            Preset {
                profile: Profile { shape: Shape::Smooth, plateau: 0.6 },
                ..Preset::plain("Band")
            },
            Preset {
                size_mm: Some(1.5),
                strength: Some(0.3),
                ..Preset::doing("Fine crease", Actions::CREASE)
            }
            .with(|setup| setup.lazy_px = 12.0),
            Preset { size_mm: Some(2.0), ..Preset::plain("Long line") }
                .with(|setup| setup.lazy_px = 30.0),
            stamp("Rivets", BuiltIn::Rivet),
            Preset { size_mm: Some(1.0), along: 1.5, ..stamp("Rivet row", BuiltIn::Rivet) },
            Preset { size_mm: Some(2.0), along: 0.5, ..stamp("Scales", BuiltIn::Scale) },
            // One layer a stroke, as tall as the strength says however
            // long the brush dwells.
            Preset::plain("Layer").with(|setup| setup.build_up = false),
            // Clay that does not build on itself: a strip of one
            // thickness, at a strength that reaches its plane.
            Preset { strength: Some(0.3), ..Preset::classic("Clay strips", BrushKind::Clay) }
                .with(|setup| setup.build_up = false),
            // A picture across the tip, set down a width apart, a layer
            // each: a bar across the stroke every so often.
            Preset {
                tip: Some(StampOf::BuiltIn(BuiltIn::Bar)),
                size_mm: Some(1.5),
                strength: Some(0.6),
                ..Preset::plain("Stitches")
            }
            .with(|setup| (setup.build_up, setup.dabs) = (false, 1.0)),
            // The brushes that add (`app/adding.rs`): a shape set down by
            // a drag, a cable laid or hung. Each joined softly.
            //
            // The five shapes are one insert brush, *Simple shapes*, with
            // one of them in hand (`app/insert_brushes.rs`), at the
            // maintainer's word on 2026-11-28: "All the current insertable
            // models then go into a 'simple shapes' insert brush." They
            // were six buttons until then, Ball, Knob (a ball held off by
            // 0.8), Box, Cylinder, Cone and Ring, each held off as suited
            // it; one brush has one lift, its middle on the surface as
            // Ball's was, and *Held off* changes it.
            Preset::adding(SIMPLE_SHAPES, joined(Kind::Shape(Form::Ball), 0.0)),
            Preset::adding("Cable", joined(Kind::Laid, 0.5)),
            Preset::adding(
                "Pipe",
                Setup { start: End::Flange, end: End::Flange, ..joined(Kind::Laid, 1.0) },
            ),
            Preset::adding("Hung cable", Setup { sag: 0.15, ..joined(Kind::Hung, 1.0) }),
            // The vector displacement maps that come with it: each a
            // shape that leans over itself, stamped by a drag.
            Preset::adding("Stud", Setup::plain(Kind::Map(MapOf::BuiltIn(BuiltInMap::Stud)))),
            Preset::adding("Horn", Setup::plain(Kind::Map(MapOf::BuiltIn(BuiltInMap::Horn)))),
            Preset::adding("Shingle", Setup::plain(Kind::Map(MapOf::BuiltIn(BuiltInMap::Shingle)))),
        ];
        // In the order of their groups, which is the order of the palette.
        GROUPS
            .iter()
            .flat_map(|(_, names)| names.iter())
            .map(|name| {
                let found = made.iter().find(|preset| preset.name == *name);
                found
                    .unwrap_or_else(|| panic!("no brush called {name} to put in its group"))
                    .clone()
            })
            .collect()
    });
    &CORE
}

/// How far under the surface Scrape holds its plane, in radii of the
/// brush: under half of how far proud Clay holds its own (0.35), so that
/// a scraper takes a shaving where clay lays a strip.
const SCRAPE_DEPTH: f32 = -0.15;

/// The brushes that come with the application, by what they are for: a
/// heading on the palette, and the names under it in the order they are
/// shown. Thirty names in one block were a lot of names to read. Each
/// group fills its rows of three, but for Add, whose last row has one
/// since the five shapes became one insert brush (issue 218): two brushes
/// made up to fill it would be two the maintainer did not ask for.
pub(super) const GROUPS: [(&str, &[&str]); 3] = [
    (
        "Sculpt",
        &[
            // The first eight are what the keys 1 to 8 pick (`viewport.rs`),
            // and the first six are upstream's six in the order its 1 to 6
            // had them, so those six keys mean what they always meant.
            // Upstream's 7 and 8 were Move and Paint, which are not brushes
            // on the field and are on the tool rail. See
            // `docs/WORKSPACES.md`.
            "Draw",
            "Clay",
            "Smooth",
            "Inflate",
            "Pinch",
            "Flatten",
            "Widen",
            "Scrape",
            "Fill",
            "Polish",
            "Wear down",
            "Deflate",
            "Crease",
            "Ridge",
            "Bead",
            "Band",
            "Layer",
            "Clay strips",
        ],
    ),
    (
        "Lines and stamps",
        &["Fine crease", "Long line", "Stitches", "Rivets", "Rivet row", "Scales"],
    ),
    ("Add", &[SIMPLE_SHAPES, "Cable", "Pipe", "Hung cable", "Stud", "Horn", "Shingle"]),
];

/// Each group's heading and the places on the palette its brushes have.
pub(super) fn groups() -> impl Iterator<Item = (&'static str, std::ops::Range<usize>)> {
    GROUPS.iter().scan(0, |from, (heading, names)| {
        let places = *from..*from + names.len();
        *from = places.end;
        Some((*heading, places))
    })
}

/// Where a brush on the palette came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    /// It came with the application, and is as it came.
    Core,
    /// The user's, kept under the name of one that came with the
    /// application and standing where that one stood.
    Changed,
    /// The user's own.
    Own,
}

/// The brushes a user has kept, in the order of their names.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Presets {
    pub list: Vec<Preset>,
    /// Why each file that could not be read was not, as the status line
    /// says it. None of them is written over.
    pub unread: Vec<String>,
}

impl Presets {
    /// The palette: the brushes that come with the application, each
    /// replaced by the user's of the same name where there is one, and
    /// then the rest of the user's.
    pub fn palette(&self) -> Vec<(&Preset, Place)> {
        let mine = |name: &str| self.list.iter().find(|held| held.name == name);
        let mut palette: Vec<(&Preset, Place)> = core()
            .iter()
            .map(|came| match mine(&came.name) {
                Some(changed) => (changed, Place::Changed),
                None => (came, Place::Core),
            })
            .collect();
        let came = |name: &str| core().iter().any(|came| came.name == name);
        palette.extend(
            self.list.iter().filter(|held| !came(&held.name)).map(|held| (held, Place::Own)),
        );
        palette
    }

    /// Read brushes out of the text of a file, or why it is not one:
    /// [`brushes_of`].
    ///
    /// A name used twice is one brush, the later line's.
    #[cfg(test)]
    pub fn parse(text: &str) -> Result<Self, Unread> {
        Ok(Self::of(brushes_of(text)?))
    }

    /// These brushes, as a file's: a name used twice is one brush, the
    /// later line's.
    #[cfg(test)]
    fn of(brushes: Vec<Preset>) -> Self {
        let mut presets = Self::default();
        for preset in brushes {
            presets.put(preset);
        }
        presets
    }

    /// The brushes of lines with no heading over them.
    #[cfg(test)]
    pub fn of_lines(text: &str) -> Self {
        Self::of(lines_of(text).collect())
    }

    /// What there is to say of the files that were not read: a refusal, or
    /// nothing.
    pub fn unread_said(&self) -> Status {
        let Some((first, more)) = self.unread.split_first() else {
            return Status::default();
        };
        Status::refused(match more.len() {
            0 => format!("brushes not read: {first}"),
            count => format!("brushes not read: {first}, and {count} more"),
        })
    }

    /// The text of a file that holds these brushes.
    pub fn to_config(&self) -> String {
        config_of(&self.list)
    }

    /// Keep a brush: in place of the one with its name, or where its name
    /// puts it. `false`, and nothing kept, when there is no room for
    /// another.
    #[debug_ensures(self.is_in_order(), "the brushes stay in the order of their names")]
    pub fn put(&mut self, preset: Preset) -> bool {
        let preset = preset.settled();
        if let Some(held) = self.list.iter_mut().find(|held| held.name == preset.name) {
            *held = preset;
            return true;
        }
        if self.list.len() >= MAX_PRESETS {
            return false;
        }
        let at = self.list.partition_point(|held| before(&held.name, &preset.name));
        self.list.insert(at, preset);
        true
    }

    /// Stop keeping the brush of this name, and hand it back.
    pub fn remove(&mut self, name: &str) -> Option<Preset> {
        let at = self.list.iter().position(|held| held.name == name)?;
        Some(self.list.remove(at))
    }

    /// Whether the brushes are in the order of their names, no name twice.
    fn is_in_order(&self) -> bool {
        self.list.windows(2).all(|pair| before(&pair[0].name, &pair[1].name))
    }

    /// The brushes kept in `places`.
    pub fn load(places: &Places) -> Self {
        Self::load_from(places.data_file(DIRECTORY).as_deref())
    }

    /// The name a new brush is kept under for the one `typed`: as a file
    /// can hold it ([`named`]), or why not, when nothing is left of it or
    /// a brush has it, on this palette or in the files of `places`. See
    /// `app/presets/new_name.rs`.
    #[debug_ensures(ret.as_ref().map_or(true, |name| self.palette().iter().all(|(held, _)| held.name != *name)))]
    pub fn new_name(&self, places: &Places, typed: &str) -> Result<String, new_name::Refused> {
        let name = named(typed).ok_or(new_name::Refused::Nameless)?;
        match self.taken(places).by(&name) {
            Some(held) => Err(new_name::Refused::Taken(held.to_string())),
            None => Ok(name),
        }
    }

    /// `name` with the first number that makes it a name
    /// [`Presets::new_name`] takes as it is.
    pub fn numbered(&self, places: &Places, name: &str) -> String {
        self.taken(places).numbered(name)
    }

    /// The names a new brush may not have, on this palette or in the files
    /// of `places`.
    pub fn taken(&self, places: &Places) -> new_name::Taken {
        new_name::Taken::of(self, places.data_file(DIRECTORY).as_deref())
    }

    /// Split out so the tests can point it at a directory of their own:
    /// the brushes of its files, and none when there is no directory.
    pub fn load_from(directory: Option<&Path>) -> Self {
        let mut presets = Self::default();
        let Some(directory) = directory.filter(|directory| directory.is_dir()) else {
            return presets;
        };
        for file in files_in(directory) {
            match read(&file) {
                Ok(held) => {
                    for preset in held {
                        presets.put(preset);
                    }
                }
                Err(why) => {
                    let called = file.file_name().unwrap_or_default().to_string_lossy();
                    presets.unread.push(format!("{} {why}", crate::files::shown(&called)));
                }
            }
        }
        presets
    }

    /// Write a brush to its file in `places`.
    pub fn write(places: &Places, preset: &Preset) -> Result<(), String> {
        let Some(directory) = places.data_file(DIRECTORY) else {
            return Err("no data directory to write to".to_string());
        };
        write_in(&directory, preset)
    }

    /// Take a brush's file away from `places`.
    pub fn erase(places: &Places, name: &str) -> Result<(), String> {
        let Some(directory) = places.data_file(DIRECTORY) else {
            return Err("no data directory to write to".to_string());
        };
        strike(&directory, name)
    }
}

/// The layout of a brush file: a `format` line, which is its first entry,
/// then a brush a line. Changed when a line comes to mean something else,
/// and then a file of the old number is not read (no reader of an old
/// layout is kept).
const FORMAT: u32 = 1;

/// What the first entry of a brush file is called, as in the settings'
/// files (`settings.rs`). A brush may have the name: it is not the first.
const FORMAT_KEY: &str = "format";

/// The text of a file that holds `brushes`, in that order.
fn config_of(brushes: &[Preset]) -> String {
    let mut text = format!(
        "# A HaniSculpt brush: its name, then its settings.\n\
         # Safe to edit by hand, and to hand to somebody else.\n\
         {FORMAT_KEY} = {FORMAT}\n",
    );
    for preset in brushes {
        text.push_str(&preset.line());
    }
    text
}

/// Why a brush file is not read, said after its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Unread {
    /// Its `format` is a later build's.
    Newer,
    /// Its first entry is no `format` line, or one that is no number or an
    /// older build's.
    NotOurs,
    /// It is not text, or could not be opened.
    Failed(String),
}

impl std::fmt::Display for Unread {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unread::Newer => write!(out, "is from a newer version"),
            Unread::NotOurs => write!(out, "does not begin with {FORMAT_KEY} = {FORMAT}"),
            Unread::Failed(why) => write!(out, "could not be read: {why}"),
        }
    }
}

/// The brushes of the text of a file, in the order they are written, two of
/// one name both among them; or why it is not a brush file of this build's.
pub(super) fn brushes_of(text: &str) -> Result<Vec<Preset>, Unread> {
    let mut entries = crate::paths::entries(text);
    let (_, format) =
        entries.next().filter(|(key, _)| *key == FORMAT_KEY).ok_or(Unread::NotOurs)?;
    match format.parse::<u32>() {
        Ok(FORMAT) => Ok(brushes(entries).collect()),
        Ok(newer) if newer > FORMAT => Err(Unread::Newer),
        _ => Err(Unread::NotOurs),
    }
}

/// The brushes of the file at `path`, as [`brushes_of`] has them.
fn read(path: &Path) -> Result<Vec<Preset>, Unread> {
    let text = std::fs::read_to_string(path).map_err(|why| Unread::Failed(why.to_string()))?;
    brushes_of(&text)
}

/// A brush for each entry that has a name one can have.
fn brushes<'a>(entries: impl Iterator<Item = (&'a str, &'a str)>) -> impl Iterator<Item = Preset> {
    entries.filter_map(|(key, value)| Some(Preset::plain(&named(key)?).take(value)))
}

/// The brushes of lines with no heading over them, for a test.
#[cfg(test)]
pub(super) fn lines_of(text: &str) -> impl Iterator<Item = Preset> + '_ {
    brushes(crate::paths::entries(text))
}

/// Whether one name comes before another on the palette: by its letters
/// whatever their case, and by the name itself between two that differ
/// only in case, so that the order is one order.
fn before(one: &str, other: &str) -> bool {
    (one.to_lowercase(), one) < (other.to_lowercase(), other)
}

/// The brush files in a directory, in the order of their names.
fn files_in(directory: &Path) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = read
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case(EXTENSION))
        })
        .collect();
    files.sort();
    files
}

/// What a brush's file is called before its extension: the letters and
/// digits of its name in lower case, with a hyphen for each run of
/// anything else. A name of nothing but anything else is `brush`.
fn stem_of(name: &str) -> String {
    let mut stem = String::new();
    for character in name.chars() {
        if character.is_alphanumeric() {
            stem.extend(character.to_lowercase());
        } else if !stem.is_empty() && !stem.ends_with('-') {
            stem.push('-');
        }
    }
    let stem = stem.trim_end_matches('-');
    if stem.is_empty() { EXTENSION.to_string() } else { stem.to_string() }
}

/// Take the brush of this name out of every file in the directory that
/// has it: the file itself when the brush is all it holds, and the brush's
/// line when the file is a pack, which is written whole again
/// ([`crate::files::write_replacing`]).
fn strike(directory: &Path, name: &str) -> Result<(), String> {
    strike_but(directory, name, None)
}

/// [`strike`], in every file but `kept`.
fn strike_but(directory: &Path, name: &str, kept: Option<&Path>) -> Result<(), String> {
    for file in files_in(directory) {
        if Some(file.as_path()) == kept {
            continue;
        }
        // One that is not read is not written over.
        let Ok(mut held) = read(&file) else {
            continue;
        };
        // Every other brush of the file, though it has more than the palette
        // shows ([`MAX_PRESETS`]).
        let all = held.len();
        held.retain(|preset| preset.name != name);
        if held.len() == all {
            continue;
        }
        if held.is_empty() {
            std::fs::remove_file(&file).map_err(|why| {
                let called = file.file_name().unwrap_or_default().to_string_lossy();
                format!("could not take away {called}: {why}")
            })?;
        } else {
            crate::files::write_replacing(&file, config_of(&held).as_bytes())?;
        }
    }
    Ok(())
}

/// Write a brush to a file of its own in the directory, in place of
/// wherever in the directory it was before.
///
/// The new file is written whole first, and only then is the brush struck
/// from the files it was in: a write that fails leaves it where it was,
/// and an interruption between the two leaves it in both (issue 423). Its
/// file is the one that holds it alone, if one does, written over by way
/// of a file beside it; otherwise a new one.
///
/// Two names may come to one file name ("Wet clay" and "wet-clay"). The
/// second is given a number after it and does not write over the first.
fn write_in(directory: &Path, preset: &Preset) -> Result<(), String> {
    let alone = |file: &PathBuf| {
        read(file).is_ok_and(|held| matches!(&held[..], [one] if one.name == preset.name))
    };
    let stem = stem_of(&preset.name);
    let file = files_in(directory).into_iter().find(alone).unwrap_or_else(|| {
        (1..)
            .map(|count| {
                let stem = if count == 1 { stem.clone() } else { format!("{stem}-{count}") };
                directory.join(format!("{stem}.{EXTENSION}"))
            })
            .find(|file| !file.exists())
            .expect("a count that has no end")
    });
    let text = Presets { list: vec![preset.clone()], unread: Vec::new() }.to_config();
    crate::files::write_replacing(&file, text.as_bytes())?;
    strike_but(directory, &preset.name, Some(&file))
}

#[cfg(test)]
mod tests {
    use hani_core::testing::Scratch;

    use super::*;

    /// A brush in a pack, kept to a file of its own that cannot be written,
    /// is still in the pack: it was struck from the pack first, and lost
    /// (issue 423). The write is made to fail by a folder where the file
    /// beside it would go, which fails for root too.
    #[test]
    fn a_brush_whose_write_fails_is_still_on_disk() {
        let directory = Scratch::new("brush-write-fails");
        let pack = Presets { list: vec![full("Crease"), full("Other")], unread: Vec::new() };
        std::fs::write(directory.join("pack.brush"), pack.to_config()).unwrap();
        let _blocked = crate::files::InTheWay::of(&directory.join("crease.brush"));
        let why = write_in(&directory, &full("Crease")).expect_err("written through a folder");
        assert!(why.starts_with("crease.brush: "), "{why}");
        let back = Presets::load_from(Some(&*directory));
        assert_eq!(
            back,
            Presets::parse(&pack.to_config()).unwrap(),
            "a write that failed changed the pack"
        );
        assert!(back.list.iter().any(|held| held.name == "Crease"), "the brush was lost");
    }

    /// A brush kept again, changed, whose write fails is its old self in
    /// its file still: the file was taken away and written again, and a
    /// write that failed between the two lost it. The write is made to fail
    /// by a folder where the file beside it would go.
    #[test]
    fn a_brush_kept_again_whose_write_fails_is_whole() {
        let directory = Scratch::new("brush-again-fails");
        let crease = made("Crease", Actions::CREASE);
        write_in(&directory, &crease).expect("writing");
        let file = directory.join("crease.brush");
        let before = std::fs::read_to_string(&file).unwrap();
        let _blocked = crate::files::InTheWay::of(&directory.join("crease.brush"));
        let changed = crease.clone().with(|setup| setup.lazy_px = 40.0);
        let why = write_in(&directory, &changed).expect_err("written through a folder");
        assert!(why.starts_with("crease.brush: "), "{why}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
        assert_eq!(Presets::load_from(Some(&*directory)).list, [crease]);
    }

    /// Every setting a preset has, none of them at its default.
    fn full(name: &str) -> Preset {
        Preset {
            name: name.to_string(),
            kind: BrushKind::Clay,
            setup: BrushSetup { lazy_px: 17.5, size_from_pressure: 0.4, ..BrushSetup::default() },
            profile: Profile { shape: Shape::Sharp, plateau: 0.4 },
            size_mm: Some(4.25),
            strength: Some(0.33),
            stamp: Some((StampOf::BuiltIn(BuiltIn::Scale), 0.6)),
            along: 2.5,
            tip: None,
            add: None,
            models: Vec::new(),
        }
    }

    /// The same, as a brush on the field with amounts of its own, a
    /// picture across its tip and a pattern, one layer a stroke, in dabs.
    fn made(name: &str, actions: Actions) -> Preset {
        let tip = Some(StampOf::BuiltIn(BuiltIn::Star));
        let setup = BrushSetup {
            custom: Some(actions),
            pattern: Pattern { kind: PatternKind::Weave, scale_mm: 3.25, depth: 0.45 },
            build_up: false,
            dabs: 1.5,
            ..full(name).setup
        };
        Preset { stamp: None, setup, tip, ..full(name) }.settled()
    }

    /// Brushes written and read back are the brushes that were written:
    /// every setting, for amounts of every kind, for each kind of stamp
    /// and for a plain brush.
    #[test]
    fn brushes_come_back_from_their_file_as_they_went_in() {
        let nothing = Actions::default();
        let mut presets = Presets::default();
        for preset in [
            full("Scales, big"),
            Preset { stamp: Some((StampOf::InHand, 0.11)), ..full("My own picture") },
            Preset { along: 0.0, ..full("One scale") },
            made("Crease: fine", Actions::CREASE),
            made("Spread", Actions { pinch: -1.0, ..nothing }),
            made("Scraper", Actions { level: 1.0, side: Side::Cut, ..nothing }),
            made("Deep clay", Actions { plane: 0.8, ..Actions::CLAY }),
            made(
                "Everything",
                Actions {
                    push: 0.25,
                    inflate: -0.5,
                    pinch: 0.75,
                    gather: -0.4,
                    smooth: 0.1,
                    level: 0.9,
                    plane: -0.3,
                    side: Side::Fill,
                },
            ),
            made("Nothing at all", nothing),
            Preset::plain("Plain"),
            Preset { tip: Some(StampOf::InHand), ..Preset::plain("My own tip") },
            Preset {
                stamp: Some((
                    StampOf::Own(super::super::maps::MapName::new("Brick wall").unwrap()),
                    0.4,
                )),
                ..full("A kept picture")
            },
            Preset {
                tip: Some(StampOf::Own(super::super::maps::MapName::new("bark_2").unwrap())),
                ..Preset::plain("A kept tip")
            },
            Preset::adding(
                "Conduit",
                Setup {
                    separate: true,
                    blend: 1.5,
                    lift: -0.25,
                    start: End::Collar,
                    end: End::Ball,
                    sag: 0.4,
                    ..Setup::plain(Kind::Hung)
                },
            ),
            Preset {
                size_mm: Some(2.5),
                ..Preset::adding("Post", Setup::plain(Kind::Shape(Form::Cone)))
            },
            Preset { kind: BrushKind::Paint, stamp: None, along: 0.0, ..full("Paint") },
            Preset { kind: BrushKind::Move, stamp: None, along: 0.0, ..full("Move") },
            Preset {
                profile: Profile { shape: Shape::Round, plateau: 0.0 },
                ..Preset::plain("Dome")
            },
        ] {
            assert!(preset.is_settled(), "{preset:?}");
            assert!(presets.put(preset));
        }
        let back = Presets::parse(&presets.to_config()).unwrap();
        assert_eq!(back, presets);
        // Controls: the fixture is not all defaults, so "it came back" is
        // not "nothing was read and the defaults matched", and the amounts
        // really are amounts of their own.
        assert!(!Preset::plain("").is(&full("")));
        assert!(presets.list.iter().filter(|preset| preset.setup.custom.is_some()).count() >= 6);
        // And the brushes that come with the application are themselves
        // lines that read back.
        for came in core() {
            assert_eq!(Presets::of_lines(&came.line()).list, vec![came.clone()], "{}", came.name);
        }
    }

    /// The keys 1 to 6 pick Draw, Clay, Smooth, Inflate, Pinch and Flatten.
    /// Each but Pinch is the classic brush of its name and nothing but
    /// itself; Pinch at 5 is the true pinch, amounts of its own. See
    /// `docs/WORKSPACES.md`.
    #[test]
    fn keys_one_to_six_are_draw_clay_smooth_inflate_pinch_and_flatten() {
        let came = core();
        let plain = [
            (0, BrushKind::Draw),
            (1, BrushKind::Clay),
            (2, BrushKind::Smooth),
            (3, BrushKind::Inflate),
            (5, BrushKind::Flatten),
        ];
        for (index, kind) in plain {
            assert_eq!(came[index].kind, kind, "key {} is not {kind:?}", index + 1);
            assert!(came[index].setup.custom.is_none(), "key {} is not plain {kind:?}", index + 1);
        }
        assert_eq!(came[4].name, "Pinch");
        assert_eq!(came[4].setup.custom, Some(Actions::GATHER), "key 5 is the true pinch");
        assert!(crate::viewport::KEYED_BRUSHES <= came.len());
    }

    /// The brushes that come with the application: each is settled, is a
    /// brush on the field or a stamp, has a name of its own that a file
    /// could hold, and they fill their rows of three, but for the last row
    /// of Add (see [`GROUPS`]).
    #[test]
    fn the_brushes_that_come_with_the_application_are_sound() {
        let came = core();
        // Every one of them is in a group, once, in the order of the
        // groups, and each group fills its rows.
        let grouped: Vec<&str> =
            GROUPS.iter().flat_map(|(_, names)| names.iter().copied()).collect();
        let names: Vec<&str> = came.iter().map(|preset| preset.name.as_str()).collect();
        assert_eq!(names, grouped);
        let mut covered = 0;
        for (heading, places) in groups() {
            assert_eq!(places.start, covered, "{heading} does not follow the group before it");
            if heading != "Add" {
                assert_eq!(places.len() % 3, 0, "{heading} does not fill its rows of three");
            }
            covered = places.end;
        }
        assert_eq!(covered, came.len());
        // The brushes that add are the group called Add, and no others.
        let (_, adds) = groups().last().expect("a last group");
        for (index, preset) in came.iter().enumerate() {
            assert_eq!(preset.add.is_some(), adds.contains(&index), "{}", preset.name);
        }
        for (index, preset) in came.iter().enumerate() {
            assert!(preset.is_settled(), "{preset:?}");
            assert!(Actions::of(preset.kind).is_some(), "{} is not a field brush", preset.name);
            assert_eq!(named(&preset.name).as_deref(), Some(preset.name.as_str()));
            assert!(
                came[..index].iter().all(|earlier| earlier.name != preset.name),
                "two brushes are called {}",
                preset.name
            );
            // No two are the same brush under two names.
            for earlier in &came[..index] {
                assert!(
                    !(earlier.is(preset) && preset.is(earlier)),
                    "{} and {} are one brush",
                    earlier.name,
                    preset.name
                );
            }
        }
        // The classic brushes are among them, each as nothing but itself,
        // but for the classic Pinch, which came off the palette on
        // 2026-11-26: the brush called Pinch now is the true pinch (see
        // `core`).
        for kind in BrushKind::ALL {
            let Some(_) = Actions::of(kind) else {
                continue;
            };
            if kind == BrushKind::Pinch {
                continue;
            }
            let classic = came.iter().find(|preset| preset.name == kind.label());
            assert_eq!(classic, Some(&Preset::classic(kind.label(), kind)), "{kind:?}");
        }
        // And the ones that cost only their settings do what they say.
        let does = |name: &str| {
            let preset = came.iter().find(|preset| preset.name == name).expect(name);
            preset.setup.custom.or_else(|| Actions::of(preset.kind)).expect("a field brush")
        };
        assert_eq!(does("Crease"), Actions::CREASE);
        assert_eq!(does("Fine crease"), Actions::CREASE);
        assert_eq!(does("Pinch"), Actions::GATHER);
        assert_eq!(does("Widen").gather, -1.0);
        assert_eq!(does("Wear down").pinch, -1.0);
        assert_eq!((does("Ridge").push, does("Ridge").gather), (0.6, 1.0));
        assert_eq!((does("Scrape").level, does("Scrape").side), (1.0, Side::Cut));
        assert_eq!((does("Fill").level, does("Fill").side), (1.0, Side::Fill));
    }

    /// Every brush, shape, side and picture there is can be named in the
    /// file, in any letter case, and a line as it was written before a
    /// brush had amounts still reads as the brush it was.
    #[test]
    fn every_brush_shape_side_and_picture_can_be_named() {
        let read = |line: &str| Presets::of_lines(line).list.remove(0);
        for kind in BrushKind::ALL {
            let line = format!("a = brush:{}", kind.label().to_uppercase());
            assert_eq!(read(&line), Preset::classic("a", kind), "{line}");
        }
        for shape in Shape::ALL {
            let line = format!("a = falloff:{}", shape.label().to_lowercase());
            assert_eq!(read(&line).profile.shape, shape, "{line}");
        }
        for side in Side::ALL {
            let line = format!("a = brush:Clay, side:{}", side.label().to_uppercase());
            let actions = read(&line).setup.custom.unwrap_or(Actions::CLAY);
            assert_eq!(actions, Actions { side, ..Actions::CLAY }, "{line}");
        }
        for kind in BuiltIn::ALL {
            let line = format!("a = stamp:{}", kind.label());
            assert_eq!(read(&line).stamp, Some((StampOf::BuiltIn(kind), DEFAULT_HEIGHT)), "{line}");
        }
        for kind in BuiltIn::ALL {
            let line = format!("a = TIP:{}", kind.label().to_lowercase());
            assert_eq!(read(&line).tip, Some(StampOf::BuiltIn(kind)), "{line}");
        }
        assert_eq!(read("a = tip:picture").tip, Some(StampOf::InHand));
        // A picture across the tip is a brush on the field's: the stamp
        // is a picture already, and Move and Paint have no tip.
        assert_eq!(read("a = tip:Star, stamp:Dome").tip, None);
        assert_eq!(read("a = brush:Paint, tip:Star").tip, None);
        // Any other name is one of the user's own pictures, if it is a
        // name a picture can be kept under.
        assert_eq!(
            read("a = tip:Cog").tip,
            Some(StampOf::Own(super::super::MapName::new("Cog").unwrap()))
        );
        assert_eq!(read("a = tip:C?g").tip, None);
        assert_eq!(read("a = stamp:Sc\tale").stamp, None);
        // One layer a stroke, and dabs, are a brush on the field's too.
        let layered = read("a = buildup:OFF, dabs:2");
        assert_eq!((layered.setup.build_up, layered.setup.dabs), (false, 2.0));
        assert!(read("a = buildup:off, buildup:on").setup.build_up);
        assert!(
            read("a = buildup:sometimes").setup.build_up,
            "a setting that made no sense was taken"
        );
        let stamp = read("a = stamp:Dome, buildup:off, dabs:2");
        assert_eq!((stamp.setup.build_up, stamp.setup.dabs), (true, 0.0));
        assert_eq!(read("a = dabs:0.1").setup.dabs, ALONG_SPEC.least());
        assert_eq!(read("a = dabs:99").setup.dabs, ALONG_SPEC.most());
        // A brush that adds: every kind a file can name, its settings in
        // any order, and nothing of an ordinary brush left on the line.
        for kind in Kind::kept() {
            let line = format!("a = lift:0.5, add:{}, join:1", kind.label().to_uppercase());
            let wanted = Setup { blend: 1.0, lift: 0.5, ..Setup::plain(kind) };
            assert_eq!(read(&line).add, Some(wanted), "{line}");
        }
        // A brush that stamps a map names it, on either side of `add:`,
        // and is not joined softly or held off the surface whatever the
        // line says. One that names no map adds nothing.
        let horn = Setup::plain(Kind::Map(MapOf::BuiltIn(BuiltInMap::Horn)));
        assert_eq!(read("a = add:Map, map:horn, join:4, lift:0.5").add, Some(horn));
        assert_eq!(read("a = map:Horn, add:map").add, Some(horn));
        assert_eq!(read("a = add:Map").add, None);
        assert_eq!(
            read("a = add:Ball, map:Horn").add.map(|setup| setup.what),
            Some(Kind::Shape(Form::Ball))
        );
        let ear = read("a = add:Map, map:My ear, as:body").add.expect("a brush that stamps");
        assert!(ear.separate);
        assert_eq!(ear.what, Kind::Map(MapOf::named("My ear").expect("a name")));
        let kept = Preset::adding("Ear", ear);
        assert_eq!(read(&kept.line()).add, Some(ear), "{}", kept.line());
        let pipe =
            read("a = add:Cable, start:Flange, end:collar, as:body, sag:0.5, size:2, lazy:9");
        let setup = pipe.add.expect("a brush that adds");
        assert_eq!((setup.start, setup.end, setup.separate), (End::Flange, End::Collar, true));
        assert_eq!(setup.sag, 0.0, "a cable that is laid does not sag");
        assert_eq!((pipe.size_mm, pipe.setup.lazy_px), (Some(2.0), 0.0));
        assert_eq!(
            read("a = add:Ball, start:Flange").add,
            Some(Setup::plain(Kind::Shape(Form::Ball)))
        );
        // Which body is a document's, and not a file's to say.
        assert_eq!(read("a = add:Body").add, None);
        assert_eq!(read("a = join:1, lift:1").add, None, "settings alone made a brush that adds");
        // A line that names no join is joined hard, as it always was, and a
        // new insert brush is written with the default's.
        assert_eq!(read("a = add:Ball").add.map(|setup| setup.blend), Some(0.0));
        let fresh = Preset::insert_brush("New");
        assert!(fresh.line().contains(&format!("join:{DEFAULT_BLEND}")), "{}", fresh.line());
        let crease = read("a = brush:Draw, size:1.5, strength:0.3, push:-0.6, pinch:1, lazy:12");
        assert_eq!(crease.setup.custom, Some(Actions::CREASE));
        assert_eq!(
            (crease.size_mm, crease.strength, crease.setup.lazy_px),
            (Some(1.5), Some(0.3), 12.0)
        );
        let clay = read("a = brush:Clay, size:6, strength:0.25, falloff:Smooth, pressure:0.5");
        assert_eq!((clay.kind, clay.setup.custom), (BrushKind::Clay, None));
    }

    /// The amounts on a line are laid over what the brush it names does,
    /// wherever on the line the brush is named, and the brush a line of
    /// amounts goes by is the one they make.
    #[test]
    fn amounts_are_laid_over_the_brush_the_line_names() {
        let read = |settings: &str| Presets::of_lines(&format!("a = {settings}")).list.remove(0);
        // Clay with its plane held further off is still a clay.
        let deep = read("brush:Clay, plane:0.8");
        assert_eq!(deep.setup.custom, Some(Actions { plane: 0.8, ..Actions::CLAY }));
        assert_eq!(deep.kind, BrushKind::Clay);
        assert_eq!(read("plane:0.8, brush:Clay"), deep, "the order on the line mattered");
        // A push in and a pinch is a crease, and goes by Draw.
        let crease = read("push:-0.6, pinch:1");
        assert_eq!((crease.kind, crease.setup.custom), (BrushKind::Draw, Some(Actions::CREASE)));
        // Amounts that are just a classic brush's are that brush.
        assert_eq!(read("brush:Smooth, smooth:1"), Preset::classic("a", BrushKind::Smooth));
        assert_eq!(read("brush:Draw, push:0, smooth:1"), Preset::classic("a", BrushKind::Smooth));
        // Amounts on a line that names a brush with none are a brush of
        // those amounts.
        let from_paint = read("brush:Paint, inflate:0.5");
        assert_eq!(from_paint.kind, BrushKind::Inflate);
        assert_eq!(from_paint.setup.custom.map(|actions| actions.inflate), Some(0.5));
        // A plane nothing is levelled to is no setting.
        assert_eq!(read("brush:Draw, plane:0.5, side:Cut"), Preset::plain("a"));
        // The push and the inflation share the voxel a stamp may move.
        let both = read("push:1, inflate:1").setup.custom.expect("amounts of its own");
        assert!(both.is_legal() && both.push > 0.0 && both.inflate > 0.0, "{both:?}");
        // A stamp has no amounts of its own.
        assert_eq!(read("stamp:Dome, push:-0.5").setup.custom, None);
    }

    /// A setting that makes no sense is left at its default and the rest of
    /// the line is kept. A number out of range is brought into it.
    #[test]
    fn a_bad_setting_costs_only_itself() {
        let plain = Preset::plain("a");
        let read = |settings: &str| Presets::of_lines(&format!("a = {settings}")).list.remove(0);

        let preset = read(
            "brush:Chisel, size:big, strength:, falloff:9, studio:Nothing, stamp:C?g, lazy:x, \
             pressure:NaN, height:inf, colour:red, , no colon here, :, push:hard, side:Left, \
             plateau:wide, lazy:20",
        );
        assert_eq!(preset, plain.clone().with(|setup| setup.lazy_px = 20.0));

        let preset = read("size:900, strength:7, lazy:-4, pressure:3, stamp:Dome, height:55");
        assert_eq!(preset.size_mm, Some(BIGGEST_MM));
        assert_eq!(preset.strength, Some(most_strength(BrushKind::Draw)));
        assert_eq!(preset.setup.lazy_px, LAZY_SPEC.least());
        assert_eq!(preset.setup.size_from_pressure, SIZE_SPEC.most());
        assert_eq!(preset.stamp, Some((StampOf::BuiltIn(BuiltIn::Dome), HEIGHT_SPEC.most())));

        let preset = read("size:0, strength:0, height:0.5, plateau:7");
        assert_eq!(preset.size_mm, Some(MIN_RADIUS_MM));
        assert_eq!(preset.strength, Some(MIN_STRENGTH));
        assert_eq!(preset.profile.plateau, PLATEAU_SPEC.most());
        assert_eq!(preset.stamp, None, "a height alone took up the stamp");

        let amounts = read("push:-9, pinch:4, smooth:-2, level:3").setup.custom.expect("amounts");
        assert_eq!(
            (amounts.push, amounts.pinch, amounts.smooth, amounts.level),
            (-1.0, 1.0, 0.0, 1.0)
        );

        // A height before its stamp on the line still counts, and a stamp
        // and amounts on one line is the stamp.
        let preset = read("height:0.8, push:-0.6, pinch:1, stamp:Bar");
        assert_eq!(preset.stamp, Some((StampOf::BuiltIn(BuiltIn::Bar), 0.8)));
        assert_eq!(preset.setup.custom, None);
        // Control: the crease on its own is taken.
        assert_eq!(read("push:-0.6, pinch:1").setup.custom, Some(Actions::CREASE));

        // A row is a row of stamps: its spacing is brought into range,
        // and without a stamp it is nothing.
        assert_eq!(read("stamp:Dome, along:9").along, ALONG_SPEC.most());
        assert_eq!(read("along:0.1, stamp:Dome").along, ALONG_SPEC.least());
        assert_eq!(read("along:2").along, 0.0, "a row of no stamp");
        assert_eq!(read("along:2, push:-0.6, pinch:1").along, 0.0);
        assert_eq!(read("stamp:Dome, along:x").along, 0.0);
        assert_eq!(read("stamp:Dome, along:2").along, 2.0);
    }

    /// A name is what the file can hold as a key: no `=`, no `#`, no line
    /// ends, single spaces, and no longer than a button.
    #[test]
    fn a_name_is_made_safe_for_the_file() {
        assert_eq!(named("  Fine   crease \n").as_deref(), Some("Fine crease"));
        assert_eq!(named("a = b").as_deref(), Some("a b"));
        assert_eq!(named("# not a comment").as_deref(), Some("not a comment"));
        assert_eq!(named("line\none\ttwo\u{7}").as_deref(), Some("lineonetwo"));
        assert_eq!(named(""), None);
        assert_eq!(named(" =#\n "), None);
        let long = named(&"ab ".repeat(40)).expect("a name");
        assert!(long.chars().count() <= LONGEST_NAME, "{long:?}");
        assert!(!long.ends_with(' '), "{long:?} ends in a space the file would trim");
        // Characters, not bytes: a name in another script is not cut in
        // the middle of a letter.
        let wide = named(&"\u{00e9}".repeat(60)).expect("a name");
        assert_eq!(wide.chars().count(), LONGEST_NAME);

        // And a name made safe is a name that comes back from the file.
        for name in ["a = b", "# x", "  two  words  ", "Fine crease, small: 1.5"] {
            let name = named(name).expect("a name");
            let presets = Presets { list: vec![Preset::plain(&name)], unread: Vec::new() };
            assert_eq!(Presets::parse(&presets.to_config()).unwrap(), presets, "{name:?}");
        }
    }

    /// A name used again replaces the brush that had it, the brushes are
    /// kept in the order of their names, and there is room for only so
    /// many.
    #[test]
    fn a_name_used_again_replaces_and_the_list_has_an_end() {
        let sized = |name: &str, size: f32| Preset { size_mm: Some(size), ..Preset::plain(name) };
        let mut presets =
            Presets::of_lines("b = size:2\nA = size:1\nc = size:4\na = size:5\nb = size:3\n");
        let names: Vec<&str> = presets.list.iter().map(|preset| preset.name.as_str()).collect();
        assert_eq!(names, ["A", "a", "b", "c"], "not in the order of their names");
        assert_eq!(presets.list[2], sized("b", 3.0), "the later line did not replace the earlier");

        for index in 0..MAX_PRESETS + 5 {
            presets.put(Preset::plain(&format!("p{index:02}")));
        }
        assert_eq!(presets.list.len(), MAX_PRESETS);
        assert!(!presets.put(Preset::plain("one more")), "there was room past the end");
        // Replacing one that is there is not adding one.
        assert!(presets.put(sized("b", 9.0)));
        assert_eq!(presets.list[2], sized("b", 9.0));
        assert_eq!(presets.list.len(), MAX_PRESETS);
        // And taking one out makes room for one.
        assert_eq!(presets.remove("b"), Some(sized("b", 9.0)));
        assert_eq!(presets.remove("b"), None);
        assert!(presets.put(Preset::plain("one more")));

        // A file with more lines than that keeps the first of them.
        let many: String =
            (0..MAX_PRESETS + 9).map(|index| format!("n{index:02} = size:2\n")).collect();
        let read = Presets::of_lines(&many);
        assert_eq!(read.list.len(), MAX_PRESETS);
        assert_eq!(read.list[MAX_PRESETS - 1].name, format!("n{}", MAX_PRESETS - 1));
    }

    /// The palette is the brushes that come with the application and then
    /// the user's. One of the user's with the name of one that came stands
    /// where that one stood, and taking it away puts that one back.
    #[test]
    fn the_palette_is_what_came_and_then_what_was_kept() {
        let came = core();
        let mut presets = Presets::default();
        let palette = presets.palette();
        assert_eq!(palette.len(), came.len());
        assert!(
            palette
                .iter()
                .zip(came)
                .all(|((shown, place), came)| { *shown == came && *place == Place::Core })
        );

        let mine = Preset { size_mm: Some(7.0), ..Preset::plain("Zigzag") };
        let clay = Preset { strength: Some(0.5), ..Preset::classic("Clay", BrushKind::Clay) };
        assert!(presets.put(mine.clone()) && presets.put(clay.clone()));
        let palette = presets.palette();
        assert_eq!(palette.len(), came.len() + 1, "the changed one was shown twice");
        let at = came.iter().position(|came| came.name == "Clay").expect("Clay comes with it");
        assert_eq!(palette[at], (&clay, Place::Changed));
        assert_eq!(palette[came.len()], (&mine, Place::Own));
        for (index, (shown, place)) in palette.iter().enumerate() {
            if index != at && index < came.len() {
                assert_eq!((*shown, *place), (&came[index], Place::Core));
            }
        }

        presets.remove("Clay");
        assert_eq!(presets.palette()[at], (&came[at], Place::Core), "Clay did not come back");
    }

    /// Whether the brush in hand is a brush on the palette: in everything
    /// but its name, and in its size and strength only when the brush on
    /// the palette says what they are.
    #[test]
    fn a_brush_is_the_brush_in_hand_by_what_it_says() {
        let now = Preset { size_mm: Some(3.0), strength: Some(0.15), ..Preset::plain("") };
        assert!(Preset::plain("Draw").is(&now), "a brush that says nothing of its size");
        assert!(Preset { size_mm: Some(3.0), ..Preset::plain("x") }.is(&now));
        assert!(!Preset { size_mm: Some(2.0), ..Preset::plain("x") }.is(&now));
        assert!(!Preset { strength: Some(0.3), ..Preset::plain("x") }.is(&now));
        assert!(!Preset::plain("x").with(|setup| setup.lazy_px = 1.0).is(&now));
        assert!(!Preset::classic("x", BrushKind::Clay).is(&now));
        assert!(!Preset::doing("x", Actions::CREASE).is(&now));
        let round = Profile { shape: Shape::Round, plateau: 0.0 };
        assert!(!Preset { profile: round, ..Preset::plain("x") }.is(&now));
    }

    /// A file of another version, or with no heading, or that is not text, is
    /// said and not read, and neither keeping a brush nor forgetting one
    /// changes a byte of it: a renamed key read as its default, and the next
    /// *Save* wrote that over it (issue 445).
    #[test]
    fn a_brush_file_that_is_not_read_is_said_and_left_alone() {
        let directory = Scratch::new("brush-not-read");
        let foreign: [(&str, &[u8], &str); 5] = [
            ("crease.brush", b"format = 2\nCrease = shape:Clay\n", "is from a newer version"),
            ("b.brush", b"format = soon\nCrease = brush:Clay\n", "does not begin with format = 1"),
            ("c.brush", b"Crease = brush:Clay\n", "does not begin with format = 1"),
            ("d.brush", b"Crease = brush:Clay\nformat = 1\n", "does not begin with format = 1"),
            ("e.brush", &[0xff, 0xfe, 0x00], "could not be read: "),
        ];
        for (name, bytes, why) in foreign {
            std::fs::write(directory.join(name), bytes).expect("writing");
            let read = Presets::load_from(Some(&*directory));
            assert!(read.list.is_empty(), "{name} was read");
            let said = read.unread_said();
            assert!(said.is_a_refusal(), "{said}");
            assert!(said.starts_with(&format!("brushes not read: {name} {why}")), "{said}");

            let crease = made("Crease", Actions::CREASE);
            write_in(&directory, &crease).expect("writing");
            assert_eq!(Presets::load_from(Some(&*directory)).list, [crease]);
            strike(&directory, "Crease").expect("forgetting");
            assert_eq!(std::fs::read(directory.join(name)).expect("still there"), bytes);
            std::fs::remove_file(directory.join(name)).expect("the fixture's own");
        }
        assert_eq!(Presets::load_from(Some(&*directory)), Presets::default());
    }

    /// A pack of more brushes than the palette shows loses the one that is
    /// forgotten, or kept again in a file of its own, and no other. It was cut
    /// to as many as the palette shows.
    #[test]
    fn a_long_pack_loses_one_brush_and_no_more() {
        let directory = Scratch::new("brush-long-pack");
        let file = directory.join("pack.brush");
        let named = |at: usize| format!("Pack {at:02}");
        let pack: Vec<Preset> =
            (0..MAX_PRESETS + 6).map(|at| Preset::plain(&named(at)).settled()).collect();
        std::fs::write(&file, config_of(&pack)).expect("writing");
        strike(&directory, &named(3)).expect("forgetting");
        write_in(&directory, &Preset::plain(&named(5))).expect("keeping");
        let left = read(&file).expect("a pack");
        let gone = [named(3), named(5)];
        let expected: Vec<Preset> =
            pack.into_iter().filter(|preset| !gone.contains(&preset.name)).collect();
        assert_eq!(left, expected);
    }

    /// The heading is the first entry and no other, so a brush may be called
    /// what it is.
    #[test]
    fn a_brush_may_be_called_format() {
        let format = Presets::of(vec![Preset::plain("format"), Preset::plain("a")]);
        assert_eq!(Presets::parse(&format.to_config()), Ok(format));
    }

    /// A brush is a file of its own, named after it, and comes back from
    /// the directory; forgetting it takes the file away; and a file
    /// somebody else made, whatever it is called and however many brushes
    /// it holds, is read too.
    #[test]
    fn a_brush_is_a_file_of_its_own() {
        let directory = Scratch::new("brush-files");
        let there = || {
            let mut names: Vec<String> = files_in(&directory)
                .iter()
                .filter_map(|file| Some(file.file_name()?.to_string_lossy().into_owned()))
                .collect();
            names.sort();
            names
        };
        let load = || Presets::load_from(Some(&*directory));
        assert_eq!(load(), Presets::default(), "an empty directory is no brushes");

        let crease = made("Crease: FINE", Actions::CREASE);
        let scales = full("Écailles 2");
        write_in(&directory, &crease).expect("writing");
        write_in(&directory, &scales).expect("writing");
        assert_eq!(there(), ["crease-fine.brush", "écailles-2.brush"]);
        let mut kept = Presets::default();
        assert!(kept.put(crease.clone()) && kept.put(scales.clone()));
        assert_eq!(load(), kept);

        // Kept again, changed: one file still, and the change in it.
        let changed = crease.clone().with(|setup| setup.lazy_px = 40.0);
        write_in(&directory, &changed).expect("writing");
        assert_eq!(there().len(), 2);
        assert_eq!(load().list[0], changed);

        // Two names that come to one file name are two files.
        let other = Preset::plain("crease fine");
        write_in(&directory, &other).expect("writing");
        assert_eq!(there(), ["crease-fine-2.brush", "crease-fine.brush", "écailles-2.brush"]);
        assert_eq!(load().list.len(), 3);

        // A pack from somebody else, and a file that is not a brush.
        std::fs::write(
            directory.join("From a friend.BRUSH"),
            "format = 1\nOne = brush:Clay\nTwo = size:2\n",
        )
        .expect("writing");
        std::fs::write(directory.join("notes.txt"), "Three = brush:Clay\n").expect("writing");
        let names: Vec<String> = load().list.into_iter().map(|preset| preset.name).collect();
        // In the order of their names, which is the order of their
        // characters and not a dictionary's: an accented capital comes
        // after the plain letters.
        assert_eq!(names, ["crease fine", "Crease: FINE", "One", "Two", "Écailles 2"]);

        // Forgetting one out of a pack leaves the rest of the pack, and
        // forgetting the last of a file takes the file.
        strike(&directory, "One").expect("striking");
        assert_eq!(load().list.len(), 4);
        assert!(directory.join("From a friend.BRUSH").is_file());
        strike(&directory, "Two").expect("striking");
        assert!(!directory.join("From a friend.BRUSH").exists());
        strike(&directory, "Crease: FINE").expect("striking");
        assert_eq!(there(), ["crease-fine-2.brush", "écailles-2.brush"]);
        strike(&directory, "nobody").expect("striking a brush that is not there");
        assert_eq!(load().list.len(), 2);
        assert!(directory.join("notes.txt").is_file(), "a file that is no brush was touched");
    }

    /// What a brush's file is called is made of its name and is a name a
    /// file can have.
    #[test]
    fn a_file_is_named_after_its_brush() {
        assert_eq!(stem_of("Fine crease"), "fine-crease");
        assert_eq!(stem_of("  A/B\\C: d?  "), "a-b-c-d");
        assert_eq!(stem_of("..."), "brush");
        assert_eq!(stem_of("Ünïcode 世界"), "ünïcode-世界");
        for name in ["../../etc/passwd", "a\0b", "CON", "x".repeat(80).as_str(), "*?<>|\""] {
            let stem = stem_of(name);
            assert!(!stem.is_empty());
            assert!(
                stem.chars().all(|character| character.is_alphanumeric() || character == '-'),
                "{stem:?} from {name:?}"
            );
        }
    }

    /// The file is a user's to edit, so anything may be in it. Whatever is,
    /// reading it does not panic, and every preset read has a usable name
    /// and every number in its range.
    #[test]
    fn a_damaged_file_reads_without_panicking_and_into_range() {
        let mut good = Presets::default();
        for preset in [
            full("Scales"),
            made("Crease", Actions::CREASE),
            made(
                "Scraper",
                Actions { level: 0.7, plane: -0.2, side: Side::Cut, ..Actions::default() },
            ),
            Preset::plain("Plain"),
        ] {
            good.put(preset);
        }
        let good = good.to_config();
        let pool: Vec<char> =
            "=:,#\n \t.-+eE0123456789NaNinfBrushstampheightpushlevelside\u{0}\u{7f}\u{e9}\u{4e16}"
                .chars()
                .collect();
        // A small generator of its own, so that the damage is the same
        // damage on every run.
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = move |below: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % below as u64) as usize
        };
        let (mut kept, mut changed) = (0_usize, 0_usize);
        for _ in 0..4000 {
            let mut text: Vec<char> = good.chars().collect();
            for _ in 0..1 + next(6) {
                let at = next(text.len());
                match next(3) {
                    0 => text[at] = pool[next(pool.len())],
                    1 => text.insert(at, pool[next(pool.len())]),
                    _ => {
                        text.remove(at);
                    }
                }
            }
            let text: String = text.into_iter().collect();
            let read = Presets::of_lines(&text);
            assert!(read.list.len() <= MAX_PRESETS);
            assert!(read.is_in_order(), "{text:?}");
            for preset in &read.list {
                assert_eq!(named(&preset.name).as_deref(), Some(preset.name.as_str()), "{text:?}");
                assert!(preset.is_settled(), "{text:?}");
                assert!(
                    preset.size_mm.is_none_or(|size| (MIN_RADIUS_MM..=BIGGEST_MM).contains(&size)),
                    "{text:?}"
                );
                assert!(
                    preset
                        .strength
                        .is_none_or(|strength| (MIN_STRENGTH..=most_strength(preset.kind))
                            .contains(&strength)),
                    "{text:?}"
                );
                assert!(LAZY_SPEC.range().contains(&preset.setup.lazy_px), "{text:?}");
                assert!(SIZE_SPEC.range().contains(&preset.setup.size_from_pressure), "{text:?}");
                if let Some((_, height)) = preset.stamp {
                    assert!(HEIGHT_SPEC.range().contains(&height), "{text:?}");
                    assert!(
                        preset.along == 0.0 || ALONG_SPEC.range().contains(&preset.along),
                        "{text:?}"
                    );
                }
                // And what was read is itself a file that reads back.
                let alone = Presets { list: vec![preset.clone()], unread: Vec::new() };
                assert_eq!(Presets::parse(&alone.to_config()).unwrap(), alone, "{text:?}");
            }
            kept += read.list.len();
            changed += usize::from(read != Presets::of_lines(&good));
        }
        // Controls: the damage was survivable often enough to have tested
        // the reader (most presets were still read), and was damage (most
        // files read differently from the good one).
        assert!(kept > 4000 * 3, "only {kept} presets were read from 4000 damaged files");
        assert!(changed > 1000, "only {changed} of 4000 damaged files read differently");
    }

    mod properties {
        use super::*;
        use proptest::prelude::*;
        use proptest::test_runner::TestCaseResult;

        fn actions() -> impl Strategy<Value = Actions> {
            // Mostly in range and on a slider's steps, sometimes well out.
            let amount =
                || prop_oneof![(-20_i32..=20).prop_map(|step| step as f32 * 0.05), -3.0_f32..3.0];
            let side = prop::sample::select(Side::ALL.to_vec());
            (amount(), amount(), amount(), amount(), amount(), amount(), side, amount()).prop_map(
                |(push, inflate, pinch, smooth, level, plane, side, gather)| Actions {
                    push,
                    inflate,
                    pinch,
                    gather,
                    smooth,
                    level,
                    plane,
                    side,
                },
            )
        }

        prop_compose! {
            /// A pattern, its numbers in and out of range.
            fn pattern()(
                kind in prop::sample::select(PatternKind::ALL.to_vec()),
                scale_mm in -1.0_f32..20.0,
                depth in -0.5_f32..1.5,
            ) -> Pattern {
                Pattern { kind, scale_mm, depth }
            }
        }

        fn stamp() -> impl Strategy<Value = Option<(StampOf, f32)>> {
            let picture = prop_oneof![
                Just(StampOf::InHand),
                prop::sample::select(BuiltIn::ALL.to_vec()).prop_map(StampOf::BuiltIn),
                "[a-z][a-z0-9 _-]{0,20}[a-z0-9]"
                    .prop_filter("not a name a brush file means something else by", |name| {
                        crate::app::brush_pictures::name_for(name).is_ok()
                    })
                    .prop_map(|name| StampOf::Own(
                        crate::app::MapName::new(&name).expect("a name")
                    )),
            ];
            prop::option::of((picture, hani_core::testing::float_in(0.02..=1.0)))
        }

        prop_compose! {
            /// A brush that adds, as a file could give it: any kind a
            /// file can name, its numbers in and out of range.
            fn setup()(
                what in prop::sample::select(
                    Kind::kept().chain([Kind::Nothing]).collect::<Vec<_>>()
                ),
                separate in any::<bool>(),
                blend in -1.0_f32..4.0,
                lift in -2.0_f32..2.0,
                start in prop::sample::select(End::ALL.to_vec()),
                end in prop::sample::select(End::ALL.to_vec()),
                sag in -0.5_f32..1.5,
                turn in prop_oneof![
                    Just(glam::Quat::IDENTITY),
                    (-1.0_f32..1.0, -1.0_f32..1.0, -1.0_f32..1.0, -1.0_f32..1.0)
                        .prop_map(|(x, y, z, w)| glam::Quat::from_xyzw(x, y, z, w)),
                ],
            ) -> Setup {
                Setup { what, separate, blend, lift, start, end, sag, turn }
            }
        }

        prop_compose! {
            /// A brush as the panel could have it in hand, or a file give
            /// it, before it is settled.
            fn preset()(
                kind in prop::sample::select(BrushKind::ALL.to_vec()),
                custom in prop::option::of(actions()),
                shape in prop::sample::select(Shape::ALL.to_vec()),
                plateau in -0.5_f32..1.5,
                size_mm in prop::option::of(MIN_RADIUS_MM..=BIGGEST_MM),
                strength in prop::option::of(hani_core::testing::float_in(MIN_STRENGTH..=1.0)),
                stamp in stamp(),
                tip in stamp(),
                build_up in any::<bool>(),
                pattern in pattern(),
                add in prop::option::weighted(0.3, setup()),
                models in prop::collection::vec(model(), 0..6),
                dabs in prop_oneof![Just(0.0_f32), -1.0_f32..=6.0],
                along in prop_oneof![Just(0.0_f32), 0.5_f32..=4.0],
                lazy_px in prop_oneof![Just(0.0_f32), 0.0_f32..=80.0],
                size_from_pressure in 0.0_f32..=1.0,
            ) -> Preset {
                Preset {
                    name: "A brush".to_string(),
                    kind,
                    setup: BrushSetup {
                        custom,
                        pattern,
                        build_up,
                        dabs,
                        lazy_px,
                        size_from_pressure,
                    },
                    profile: Profile { shape, plateau },
                    size_mm,
                    strength,
                    stamp,
                    along,
                    tip: tip.map(|(picture, _)| picture),
                    add,
                    models,
                }
            }
        }

        /// A model an insert brush can hold: one of the five shapes, or a
        /// kept one by any name a file can give.
        fn model() -> impl Strategy<Value = Model> {
            prop_oneof![
                prop::sample::select(Form::ALL.to_vec()).prop_map(Model::BuiltIn),
                "[A-Za-z][A-Za-z0-9 _-]{0,20}[A-Za-z0-9]"
                    .prop_filter_map("a name a file can hold for a kept model", |name| {
                        Model::named(&name).filter(|model| matches!(model, Model::Kept(_)))
                    }),
            ]
        }

        proptest! {
            /// Whatever a brush is, settled it is a brush a preset can be,
            /// settling it again changes nothing, and written to a file it
            /// comes back the same brush.
            #[test]
            fn any_brush_settles_and_comes_back_from_its_file(preset in preset()) {
                settles_and_comes_back(preset)?;
            }

            /// Amounts as a brush holds them are the same value for the
            /// same brush: held again they do not change, and the classic
            /// brush they go by is their family.
            #[test]
            fn amounts_are_held_one_way(actions in actions()) {
                let (kind, custom) = held(actions);
                let does = custom.or_else(|| Actions::of(kind)).expect("a field brush");
                prop_assert!(does.is_legal());
                prop_assert_eq!(does.family(), kind);
                prop_assert_eq!(held(does), (kind, custom));
            }
        }

        /// [`any_brush_settles_and_comes_back_from_its_file`] for one brush.
        fn settles_and_comes_back(preset: Preset) -> TestCaseResult {
            let settled = preset.settled();
            prop_assert!(settled.is_settled(), "{:?}", settled);
            prop_assert_eq!(settled.clone().settled(), settled.clone());
            prop_assert!(settled.is(&settled));
            let back = Presets::of_lines(&settled.line());
            prop_assert_eq!(back.list, vec![settled]);
            Ok(())
        }

        /// The brush [`any_brush_settles_and_comes_back_from_its_file`]
        /// failed on when insert brushes came to hold models, in pull
        /// request 229 (issue 218), as it shrank: a box set down, holding a
        /// kept model and the box. Its seed drew it from the strategy before
        /// `float_in`, which draws another from the same seed (issue 534).
        #[test]
        fn a_box_holding_a_kept_model_settles_and_comes_back_from_its_file() {
            let preset = Preset {
                name: "A brush".to_string(),
                kind: BrushKind::Draw,
                setup: BrushSetup { build_up: false, ..BrushSetup::default() },
                profile: Profile { shape: Shape::Smooth, plateau: 0.0 },
                size_mm: None,
                strength: None,
                stamp: None,
                along: 0.0,
                tip: None,
                add: Some(Setup {
                    what: Kind::Shape(Form::Box),
                    separate: false,
                    blend: 0.0,
                    lift: 0.0,
                    start: End::Round,
                    end: End::Round,
                    sag: 0.0,
                    turn: glam::Quat::from_xyzw(0.0, 0.0, 0.0, 1.0),
                }),
                models: vec![
                    Model::Kept(crate::app::MapName::new("Aa").expect("a name")),
                    Model::BuiltIn(Form::Box),
                ],
            };
            settles_and_comes_back(preset).unwrap();
        }
    }
}
