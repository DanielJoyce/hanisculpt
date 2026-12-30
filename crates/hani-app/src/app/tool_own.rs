// SPDX-License-Identifier: AGPL-3.0-only

//! Each tool's own radius, falloff and strength (issue 446).
//!
//! The maintainer, on 2026-12-20: radius and falloff are remembered per
//! tool, both of them, as strength was; and the mask has a falloff of its
//! own. Until then strength alone was kept per brush kind, with a slot for
//! the mask (`Hani::strengths`), and the radius and the falloff were one
//! number each for every tool: the radius set with Draw in hand was
//! Smooth's, the mask's, a cable's and the paint brush's too, and a falloff
//! chosen with the mask in hand put the sculpt brush's Round shape away.
//!
//! # Whose a number is
//!
//! The live numbers are where they always were, and every reader reads
//! them there: `Hani::brush`'s radius, falloff and strength, and
//! `StudioState::round` and `StudioState::plateau`, the Round shape the
//! falloff can be in place of a curve and how much of its middle is flat.
//! What this adds is whose each of them is ([`Owner`], one for each
//! number: [`Owners`]) and a table of the numbers of every tool not in hand
//! ([`Owned`]). When whose a number is changes, it is put away with the
//! tool it was and the new tool's is brought out
//! ([`Hani::settle_own`]). That is asked after every message
//! (`Hani::update`), so a change of tool, of brush, of paint tool, of part
//! or of the stamp's spacing cannot be missed by a handler that forgot;
//! and before and after a change that must set the new tool's numbers in
//! the same message (a brush from the palette, a bench's brush taken back:
//! [`Hani::retool`]). A message is one such change, with the messages it
//! sends itself and with what the mode puts down after it, and nothing is
//! settled inside one: a change of workspace, a button of the rail and a
//! part the mode refuses pass through other tools on their way, and none of
//! them is put away or first brought out (issues 585 and 597). A frame is
//! not one, since a replay's holds messages of its own.
//! A brush whose actions make it go by another family is that family's
//! tool, with that family's numbers, by the same door (issue 578).
//!
//! Every tool that reads a radius has one of its own, and every tool that
//! reads a falloff one of its own (`ToolInHand::reads`):
//!
//! - each sculpt brush, by its kind, Move among them;
//! - the mask, its shapes included, which read none and keep the mask's;
//! - each paint tool, by its touch (Loaded, Drybrush, Sponge, Wash,
//!   Contrast, Airbrush, Decal, Smooth; Fill reads no radius and keeps one
//!   unread) and by its bench: the paint brush taken up in Sculpt by the rail is
//!   Sculpt's, and leaves Paint's as it was, as each bench has always found
//!   its brush as it was left (`app/brush_in_hand.rs`);
//! - a row of stamps, whose radius is the size of each stamp (`StampRow`);
//! - a cable, whose radius is its thickness, on Sculpt and on Transform's
//!   Place.
//!
//! A tool that reads no radius keeps the one of the tool under it, so that
//! taking it up and putting it down changes nothing: the cut, Part,
//! Measure, the gizmo, Look, a stamp set down once. A part that is no
//! cable shares the brush's radius, as the maintainer said of it on issue
//! 333 ("the part shares it"). A row of stamps and a cable read no falloff
//! and no strength, and those stay the brush's under them.
//!
//! A tool with a falloff has the whole cross-section of its own: the curve
//! or the Round shape, and the flat middle, so that a flat middle set on
//! Draw is not the mask's ([`Hani::profile_for`]). The paint tools take a
//! curve alone, and no other shape is theirs ([`Owner::takes_a_profile`]).
//!
//! # A tool never set
//!
//! starts with what is in hand the first time it is: its radius and its
//! falloff are the ones in hand, and its strength is its kind's own
//! default (`BrushKind::default_strength`, the Smooth touch's the Smooth
//! brush's, the mask's [`super::MAX_MASK_STRENGTH`]), as the strength table
//! was seeded. From
//! then on they are its own. This is not a table of defaults for each
//! tool (issue 444).
//!
//! # Not kept between documents, nor between runs
//!
//! The table starts empty at each run, and again with each document opened,
//! begun or taken in ([`Hani::tools_start_afresh`], issue 579): a size is in
//! millimetres, and one that was right for the model that went is not for the
//! next. Until then a small model opened after a large one had Draw at the
//! size its file kept and Smooth at the largest its lattice allows. The tool
//! in hand keeps its numbers, but for the radius a document keeps with its
//! view, which is the live tool's (`Hani::apply_view`), and every other
//! starts as a tool never set does. But for a kept brush put by, under the
//! mask, under Move or on the other bench: its cross-section and its strength
//! are the brush's own, no more the model's than its picture is. It has the
//! cross-section it was put by with, for a brush that came back with another
//! tool's was said to be changed and written over with it by *Save*; and the
//! strength it was kept with, if it says one ([`Kept::size_is_gone`]). A
//! strength is a share and not millimetres, so a sculpt opened gives the tool
//! in hand none: the one saved with it was that of whatever tool was in hand
//! then, the mask's given to Draw (issue 517). A sculpt opened
//! again after an update is a file opened at the start of a run, and is no
//! exception. The workbench is no other document, and what is set there is
//! kept.

use hani_core::brush::compound::{Profile, Shape};
use hani_core::{Brush, BrushKind, FalloffCurve};

use super::picture_in_hand::Bench;
use super::presets::Preset;
use super::{Hani, MAX_MASK_STRENGTH, MIN_RADIUS_MM, Tool};
use crate::message::PaintTouch;

mod since_taken;

/// Whose a radius, a falloff or a strength is: a tool, as a person would
/// name one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Owner {
    /// A sculpt brush, by its kind, one tool wherever it is in hand. Never
    /// `BrushKind::Paint`, which is `Paint` by its bench and touch.
    Brush(BrushKind),
    /// The mask, with its shapes.
    Mask,
    /// A paint tool, by the bench it is on (the paint brush can be taken
    /// up in Sculpt too) and its touch.
    Paint(Bench, PaintTouch),
    /// A row of stamps: its radius is the size of each stamp.
    StampRow,
    /// A cable: its radius is the thickness.
    Cable,
}

impl Owner {
    /// The brush `kind` in hand on `bench`, the mask aside: a sculpt
    /// brush, or the paint tool `touch`.
    pub(crate) fn of_brush(bench: Bench, kind: BrushKind, touch: PaintTouch) -> Self {
        match kind {
            BrushKind::Paint => Self::Paint(bench, touch),
            kind => Self::Brush(kind),
        }
    }

    /// Whether its edge is a whole profile, the Round shape and a flat
    /// middle among what it can be, and not a falloff curve alone: every
    /// brush that shapes the field, Move among them, and the mask. The
    /// controls offer what this says (`app/takes.rs`).
    pub(super) fn takes_a_profile(self) -> bool {
        matches!(self, Self::Brush(_) | Self::Mask)
    }

    /// The cross-section its stamp has with the numbers `own`.
    fn profile(self, own: Own) -> Profile {
        if !self.takes_a_profile() {
            return Profile::of(own.falloff);
        }
        let shape = if own.round { Shape::Round } else { Shape::of(own.falloff) };
        Profile { shape, plateau: own.plateau }
    }

    /// Its numbers the first time it is in hand, with `in_hand` in hand.
    /// See the module's heading.
    fn first(self, in_hand: Own) -> Own {
        let strength = match self {
            Self::Brush(kind) => kind.default_strength(),
            // What it does is what Smooth does, so it starts as strong.
            Self::Paint(_, PaintTouch::Smooth) => BrushKind::Smooth.default_strength(),
            Self::Paint(..) => BrushKind::Paint.default_strength(),
            Self::Mask => MAX_MASK_STRENGTH,
            // Neither reads a strength, so neither is ever whose one is.
            Self::StampRow | Self::Cable => in_hand.strength,
        };
        let whole = self.takes_a_profile();
        Own {
            round: in_hand.round && whole,
            plateau: if whole { in_hand.plateau } else { 0.0 },
            strength,
            ..in_hand
        }
    }
}

/// A tool's own numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Own {
    pub radius: f32,
    pub falloff: FalloffCurve,
    /// The Round shape in place of the curve.
    pub round: bool,
    /// How much of the middle is flat.
    pub plateau: f32,
    pub strength: f32,
}

/// Whose each live number is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Owners {
    pub radius: Owner,
    /// The falloff, the Round shape and the flat middle.
    pub falloff: Owner,
    pub strength: Owner,
}

impl Owners {
    /// All three `owner`'s.
    pub(crate) fn all(owner: Owner) -> Self {
        Self { radius: owner, falloff: owner, strength: owner }
    }
}

/// The numbers of a tool put away.
#[derive(Debug, Clone, Copy)]
struct Kept {
    owner: Owner,
    own: Own,
    /// Its size was for a document that has gone, and starts as a tool's
    /// never set does. The rest is its own.
    size_is_gone: bool,
}

/// The table: whose the live numbers are, and the numbers of every tool
/// that has been in hand.
#[derive(Debug, Clone)]
pub(crate) struct Owned {
    of: Owners,
    /// A handful at most, one for each tool: looked through, not hashed.
    kept: Vec<Kept>,
    /// Within [`Hani::retool`], or a message ([`Hani::hold_own`]): nothing
    /// is settled until it is done.
    held: bool,
    /// What the numbers were when the brush in hand was taken up. See
    /// `app/tool_own/since_taken.rs`.
    first: Vec<since_taken::First>,
}

impl Owned {
    /// The table at the start, with the live numbers `of`'s.
    pub(crate) fn new(of: Owners) -> Self {
        Self { of, kept: Vec::new(), held: false, first: Vec::new() }
    }

    /// Whether `owner` has had a size of its own over the document in place,
    /// now put away.
    fn has_kept(&self, owner: Owner) -> bool {
        self.kept.iter().any(|kept| kept.owner == owner && !kept.size_is_gone)
    }

    /// `owner`'s numbers as last put away, or as they start with `in_hand`
    /// in hand.
    fn numbers(&self, owner: Owner, in_hand: Own) -> Own {
        match self.kept.iter().find(|kept| kept.owner == owner) {
            Some(Kept { own, size_is_gone: false, .. }) => *own,
            Some(Kept { own, size_is_gone: true, .. }) => {
                Own { radius: owner.first(in_hand).radius, ..*own }
            }
            None => owner.first(in_hand),
        }
    }

    /// `owner`'s numbers, as kept or as they start with `in_hand` in hand,
    /// changed by `change` and kept.
    fn change(&mut self, owner: Owner, in_hand: Own, change: impl FnOnce(&mut Own)) -> Own {
        let mut own = self.numbers(owner, in_hand);
        change(&mut own);
        self.kept.retain(|kept| kept.owner != owner);
        self.kept.push(Kept { owner, own, size_is_gone: false });
        own
    }
}

impl Hani {
    /// Whose the brush's numbers are, the mask aside: what the brush in
    /// hand keeps (`Hani::preset_now`) and what a brush from the palette
    /// sets.
    pub(super) fn brush_owners(&self) -> Owners {
        let brush = self.owner_of(self.brush.kind);
        let cable = self.inserts.what.is_some_and(|what| what.is_cable());
        let radius = if cable || self.placing_a_cable() {
            Owner::Cable
        } else if self.stamps_in_a_row() {
            Owner::StampRow
        } else {
            brush
        };
        Owners { radius, falloff: brush, strength: brush }
    }

    /// The brush `kind` on the bench open, with the paint tool in hand.
    pub(super) fn owner_of(&self, kind: BrushKind) -> Owner {
        Owner::of_brush(self.bench(), kind, self.touch.kind)
    }

    /// Whose the live numbers are to be, by the tool in hand.
    pub(super) fn owners(&self) -> Owners {
        match self.tool {
            Tool::Mask => Owners::all(Owner::Mask),
            Tool::Sculpt | Tool::Cut | Tool::Part | Tool::Transform | Tool::Look => {
                self.brush_owners()
            }
        }
    }

    /// The live numbers.
    fn live_own(&self) -> Own {
        Own {
            radius: self.brush.radius,
            falloff: self.brush.falloff,
            round: self.studio.round,
            plateau: self.studio.plateau,
            strength: self.brush.strength,
        }
    }

    /// `owner`'s numbers: the live ones where they are its, and the kept
    /// ones where not, or what it would start with if it has not been in
    /// hand.
    pub(super) fn own(&self, owner: Owner) -> Own {
        let live = self.live_own();
        let of = self.owned.of;
        let mut own = self.owned.numbers(owner, live);
        if of.radius == owner {
            own.radius = live.radius;
        }
        if of.falloff == owner {
            own.falloff = live.falloff;
            own.round = live.round;
            own.plateau = live.plateau;
        }
        if of.strength == owner {
            own.strength = live.strength;
        }
        own
    }

    /// Change `owner`'s numbers, in hand or kept.
    pub(super) fn set_own(&mut self, owner: Owner, change: impl FnOnce(&mut Own)) {
        let mut own = self.own(owner);
        change(&mut own);
        let own = self.owned.change(owner, own, |kept| *kept = own);
        let of = self.owned.of;
        if of.radius == owner {
            self.brush.radius = own.radius;
        }
        if of.falloff == owner {
            self.brush.falloff = own.falloff;
            self.studio.round = own.round;
            self.studio.plateau = own.plateau;
        }
        if of.strength == owner {
            self.brush.strength = own.strength;
        }
    }

    /// Put each live number away with whose it was, and bring out the one
    /// of whose it is now, where that has changed. See the module's
    /// heading.
    ///
    /// The radius brought out is held to what the document allows, which
    /// a finer detail set while it was kept may have made smaller.
    pub(super) fn settle_own(&mut self) {
        if self.owned.held {
            return;
        }
        self.settle_whose();
        self.note_the_first();
    }

    fn settle_whose(&mut self) {
        let now = self.owners();
        let was = self.owned.of;
        if now == was {
            return;
        }
        let live = self.live_own();
        let owned = &mut self.owned;
        owned.change(was.radius, live, |own| own.radius = live.radius);
        owned.change(was.falloff, live, |own| {
            own.falloff = live.falloff;
            own.round = live.round;
            own.plateau = live.plateau;
        });
        owned.change(was.strength, live, |own| own.strength = live.strength);
        // A tool never in hand starts with what is in hand, `live`, and is
        // kept from then on.
        let radius = owned.change(now.radius, live, |_| {}).radius;
        let falloff = owned.change(now.falloff, live, |_| {});
        let strength = owned.change(now.strength, live, |_| {}).strength;
        owned.of = now;
        if now.radius != was.radius {
            self.brush.radius = self.fitted(radius);
            self.first_is_fitted(now.radius);
        }
        if now.falloff != was.falloff {
            self.brush.falloff = falloff.falloff;
            self.studio.round = falloff.round;
            self.studio.plateau = falloff.plateau;
        }
        if now.strength != was.strength {
            self.brush.strength = strength;
        }
    }

    /// Make a change that may change whose the live numbers are, with the
    /// old tool's put away before it and the new tool's brought out after
    /// it: for a handler that sets the new tool's numbers in the same
    /// message, and for a change of workspace.
    ///
    /// It is one change of tool, however many tools it takes up and puts
    /// down on the way: nothing is settled inside it, by a message sent
    /// from it or a `retool` within it, so that no tool it passes through
    /// is put away or first brought out. A change of workspace passes
    /// through several: the workspace changes before the brush its bench
    /// has, and for that moment the paint brush of Paint was Sculpt's,
    /// which was brought out for the first time with Paint's numbers and
    /// kept them as its own (issue 585). While it is held, the live numbers
    /// stay the old tool's, and [`Hani::set_own`] changes the new tool's
    /// where they are kept.
    pub(super) fn retool<T>(&mut self, change: impl FnOnce(&mut Self) -> T) -> T {
        let held = self.hold_own();
        let done = change(self);
        if held {
            self.let_go_of_own();
        }
        done
    }

    /// Begin one change of tool, for [`Hani::let_go_of_own`] to end: true
    /// if it is this one's to end, and not within another.
    pub(super) fn hold_own(&mut self) -> bool {
        self.settle_own();
        !std::mem::replace(&mut self.owned.held, true)
    }

    /// End the change of tool begun by [`Hani::hold_own`].
    pub(super) fn let_go_of_own(&mut self) {
        self.owned.held = false;
        self.settle_own();
    }

    /// A brush from the palette taken up, the rest of it set: its size,
    /// falloff and strength go to the tool it is in hand as, and to no
    /// other's. With the mask up they wait with the brush, as its strength
    /// always did; a brush that adds a cable sets the cable's thickness,
    /// and one that lays a row of stamps the size of the row's stamps. A
    /// brush that says nothing of its strength keeps what its kind was last
    /// used at, as the classic brush's own button does.
    pub(super) fn preset_numbers(&mut self, preset: &Preset) {
        self.settle_own();
        let owners = self.brush_owners();
        if let Some(size) = preset.size_mm {
            let size = size.clamp(MIN_RADIUS_MM, self.max_radius());
            self.set_own(owners.radius, |own| own.radius = size);
        }
        let Profile { shape, plateau } = preset.profile;
        self.set_own(owners.falloff, |own| {
            if let Some(curve) = shape.curve() {
                own.falloff = curve;
            }
            own.round = shape == Shape::Round;
            own.plateau = super::studio::plateau_within(plateau);
        });
        if let Some(strength) = preset.strength {
            self.set_own(owners.strength, |own| own.strength = strength);
        }
    }

    /// The cross-section a stamp of `brush` has: the one in hand for the
    /// brush in hand and for the mask, and Smooth's own under Shift
    /// ([`Hani::effective_brush`]). What a stroke is laid with, and what the
    /// ring shows of it (`app/overlay.rs`).
    pub(super) fn profile_for(&self, brush: Brush) -> Profile {
        let owner = if brush.kind == self.brush.kind {
            self.owned.of.falloff
        } else {
            self.owner_of(brush.kind)
        };
        owner.profile(Own { falloff: brush.falloff, ..self.own(owner) })
    }

    /// The cross-section in hand, which FALLOFF draws and sets.
    pub(super) fn profile_in_hand(&self) -> Profile {
        self.profile_of(self.owned.of.falloff)
    }

    /// The cross-section `owner` has, in hand or kept.
    pub(super) fn profile_of(&self, owner: Owner) -> Profile {
        owner.profile(self.own(owner))
    }

    /// Another document is in place: every tool but the one in hand starts
    /// as one never set does, but for the cross-section and the strength of a
    /// kept brush put by. See the module's heading. The kept brush a tool was
    /// in hand as is not changed by it, nor by a change of its size or
    /// strength made over the document that went
    /// (`app/tool_own/since_taken.rs`).
    pub(super) fn tools_start_afresh(&mut self) {
        let of = self.owned.of;
        let brushes = self.owners_of_kept_brushes();
        self.owned.kept.retain_mut(|kept| {
            let brush = brushes.iter().find(|(owner, _)| *owner == kept.owner);
            if let Some((owner, says)) = brush {
                kept.size_is_gone = true;
                kept.own.strength = says.unwrap_or(owner.first(kept.own).strength);
            }
            brush.is_some()
        });
        for first in &mut self.owned.first {
            first.radius.take_if(|_| first.owner != of.radius);
            first.strength.take_if(|_| first.owner != of.strength);
        }
    }

    /// The size of every tool not in hand, made `size` of what it was and
    /// held to what the lattice allows: for a change to the model that
    /// changes the size in hand too.
    pub(super) fn sizes_kept(&mut self, size: impl Fn(f32) -> f32) {
        let most = self.max_radius();
        for Kept { own, .. } in &mut self.owned.kept {
            own.radius = size(own.radius).clamp(MIN_RADIUS_MM, most);
        }
        for first in &mut self.owned.first {
            first.radius = first.radius.map(|radius| size(radius).clamp(MIN_RADIUS_MM, most));
        }
    }

    /// The numbers of every tool that has been in hand, and of those whose
    /// the live ones are, as they are now: for a test that a gesture
    /// changed none of them.
    #[cfg(test)]
    pub(super) fn every_own(&self) -> Vec<(Owner, Own)> {
        let of = self.owned.of;
        let mut owners: Vec<Owner> = self.owned.kept.iter().map(|kept| kept.owner).collect();
        for owner in [of.radius, of.falloff, of.strength] {
            if !owners.contains(&owner) {
                owners.push(owner);
            }
        }
        owners.into_iter().map(|owner| (owner, self.own(owner))).collect()
    }
}

#[cfg(test)]
#[path = "tool_own_tests.rs"]
mod tool_own_tests;
