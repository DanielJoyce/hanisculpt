// SPDX-License-Identifier: AGPL-3.0-only

//! What each tool's size and strength were when the brush in hand was
//! taken up, so that *Save* can tell a number the person has changed from
//! one that was only in hand (issue 819).
//!
//! A brush that says nothing of its size takes up the size in hand, on
//! purpose, so its size differing from another day's is no change of it.
//! What is one is the size moved **since it was taken up**, and a size
//! moved and moved back is not: the two values are compared, and nothing
//! is counted.
//!
//! Kept beside the tools' own numbers ([`super::Owned`]), an entry a tool:
//! a brush whose amounts make it another family's has that family's
//! numbers from then on, and those are compared with what they were when
//! they came to hand. What the application changes and not the person is
//! changed here as well: every size when the model is scaled
//! ([`Hani::sizes_kept`]), what a file opened sets
//! ([`Hani::numbers_set_by_a_file`]), and what a tool not in hand starts
//! with over another document ([`Hani::tools_start_afresh`]), which is not
//! known until it is brought out there.
//!
//! What the kept brush **said** of them is noted with them. A brush whose
//! file says another size since, read again or restored, is not in hand at
//! that size, and is shown as changed though no hand moved it.

use super::{Hani, Owner};
use crate::app::MIN_RADIUS_MM;
use crate::app::picture_in_hand::Bench;

/// A tool's size and strength as they were when it came to hand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct First {
    pub owner: Owner,
    /// Whether it is of a part over the brush, whose own are kept under it.
    part: bool,
    /// Its size and its strength then: none where it has not had one in hand
    /// since the document was put here, and so has none of its own yet.
    pub radius: Option<f32>,
    pub strength: Option<f32>,
    /// The size and the strength the kept brush said then, which these
    /// stand for.
    said: (Option<f32>, Option<f32>),
}

/// How far apart, as a share of the larger, two numbers are that are not
/// the same number stepped up by a key and down again.
const SAME: f32 = 1.0e-4;

fn differ(was: f32, now: f32) -> bool {
    (was - now).abs() > SAME * was.abs().max(now.abs())
}

impl Owner {
    /// The bench whose brush it is a tool of.
    fn bench(self) -> Bench {
        match self {
            Self::Paint(bench, _) => bench,
            Self::Brush(_) | Self::Mask | Self::StampRow | Self::Cable => Bench::Shaping,
        }
    }
}

impl Hani {
    fn first(&self, owner: Owner) -> Option<First> {
        let part = self.part_over_a_brush();
        self.owned.first.iter().find(|first| first.owner == owner && first.part == part).copied()
    }

    /// Note the numbers of the brush in hand, for a tool of it not noted
    /// since the brush was taken up. What the kept brush says is noted with
    /// them only where they are what it says: a tool that the brush came to
    /// by a change of what it does, or by its family's own button, is at
    /// the numbers it was left at.
    pub(super) fn note_the_first(&mut self) {
        let owners = self.brush_owners();
        for owner in [owners.radius, owners.strength] {
            // Over another document, once it has them there.
            let (own, of) = (self.own(owner), self.owned.of);
            let put_away = self.owned.kept(owner).is_some();
            for first in self.owned.first.iter_mut().filter(|first| first.owner == owner) {
                if put_away || of.radius == owner {
                    first.radius.get_or_insert(own.radius);
                }
                if put_away || of.strength == owner {
                    first.strength.get_or_insert(own.strength);
                }
            }
            if self.first(owner).is_none() {
                let (own, (size, strength)) = (self.own(owner), self.kept_says());
                let is = |size: &f32| !differ(self.fitted(*size), self.fitted(own.radius));
                self.owned.first.push(First {
                    owner,
                    part: self.part_over_a_brush(),
                    radius: Some(own.radius),
                    strength: Some(own.strength),
                    said: (size.filter(is), strength.filter(|says| !differ(*says, own.strength))),
                });
            }
        }
    }

    /// A brush taken up on the open bench, its numbers set: nothing of it
    /// is changed yet. Move and the paint brush, which the rail takes up
    /// over a brush it then gives back, leave that brush's as they are.
    pub(in crate::app) fn numbers_taken_up(&mut self) {
        let (bench, owner) = (self.bench(), self.owner_of(self.brush.kind));
        let aside = matches!(owner, Owner::Paint(..) | Owner::Brush(hani_core::BrushKind::Move));
        self.owned.first.retain(|first| {
            if aside { first.owner != owner } else { first.owner.bench() != bench }
        });
        self.note_the_first();
    }

    /// The brush in hand kept as it is, by *Save* or *Save as new*: it is
    /// changed from that from now on, and what is in hand stands for what
    /// the kept brush now says, though the model has been scaled since.
    /// Not the brush under a part.
    pub(in crate::app) fn numbers_kept(&mut self) {
        let (owners, part) = (self.brush_owners(), self.part_over_a_brush());
        self.owned.first.retain(|first| {
            first.part != part || (first.owner != owners.radius && first.owner != owners.strength)
        });
        self.note_the_first();
        let (size, strength) = self.kept_says();
        for first in self.owned.first.iter_mut().filter(|first| first.part == part) {
            if first.owner == owners.radius {
                first.said.0 = size;
            }
            if first.owner == owners.strength {
                first.said.1 = strength;
            }
        }
    }

    /// The live size and strength set by a file opened, and not by hand.
    pub(in crate::app) fn numbers_set_by_a_file(&mut self) {
        let (of, live) = (self.owned.of, self.brush);
        for first in &mut self.owned.first {
            if first.owner == of.radius {
                first.radius = Some(live.radius);
            }
            if first.owner == of.strength {
                first.strength = Some(live.strength);
            }
        }
        self.note_the_first();
    }

    /// A size brought out held to what the lattice allows is `owner`'s from
    /// then on, and so what it is compared with is held down with it: a
    /// coarser lattice later gives neither back.
    pub(super) fn first_is_fitted(&mut self, owner: Owner) {
        let (least, most) = (MIN_RADIUS_MM, self.max_radius());
        for first in self.owned.first.iter_mut().filter(|first| first.owner == owner) {
            first.radius = first.radius.map(|radius| radius.clamp(least, most));
        }
    }

    /// Whether the size of the brush in hand is not the one its kept brush
    /// `says`: changed since it was taken up, or another said since. A size
    /// the lattice holds down is compared as held.
    pub(in crate::app) fn size_moved(&self, says: Option<f32>) -> bool {
        let owner = self.brush_owners().radius;
        self.first(owner).is_some_and(|first| {
            (says.is_some() && says != first.said.0)
                || first.radius.is_some_and(|radius| {
                    differ(self.fitted(radius), self.fitted(self.own(owner).radius))
                })
        })
    }

    /// The same of its strength.
    pub(in crate::app) fn strength_moved(&self, says: Option<f32>) -> bool {
        let owner = self.brush_owners().strength;
        self.first(owner).is_some_and(|first| {
            (says.is_some() && says != first.said.1)
                || first.strength.is_some_and(|was| differ(was, self.own(owner).strength))
        })
    }

    /// `radius` as the document allows it.
    pub(in crate::app) fn fitted(&self, radius: f32) -> f32 {
        radius.clamp(MIN_RADIUS_MM, self.max_radius())
    }

    /// Make a change that takes a brush up again, *Revert*, and give it
    /// back the size and the strength it was taken up at, where it `says`
    /// none of its own: the size, then the strength. A part put back so
    /// leaves the brush under it, and what was noted of that, alone.
    pub(in crate::app) fn taking_up_again(
        &mut self,
        says: (bool, bool),
        take_up: impl FnOnce(&mut Self),
    ) {
        let was = self.owned.first.clone();
        let under = self.studio.under_part.clone().filter(|_| self.inserting());
        take_up(self);
        let (owners, part) = (self.brush_owners(), self.part_over_a_brush());
        let of = |owner| was.iter().find(|first| first.owner == owner && first.part == part);
        if let Some(radius) = of(owners.radius).and_then(|first| first.radius).filter(|_| !says.0) {
            let radius = self.fitted(radius);
            self.set_own(owners.radius, |own| own.radius = radius);
        }
        let strength = of(owners.strength).and_then(|first| first.strength);
        if let Some(strength) = strength.filter(|_| !says.1) {
            self.set_own(owners.strength, |own| own.strength = strength);
        }
        self.numbers_taken_up();
        if let Some(under) = under.filter(|_| self.inserting()) {
            // Over the brush it was over, whose size a part shares. It has no
            // strength, and leaves the brush's alone.
            let size = self.own(owners.radius).radius;
            self.retool(|app| app.brush.kind = under.kind);
            self.studio.under_part = Some(under);
            self.set_own(self.brush_owners().radius, |own| own.radius = size);
            self.owned.first.extend(was.iter().filter(|first| !first.part));
            self.numbers_kept();
        }
    }
}
