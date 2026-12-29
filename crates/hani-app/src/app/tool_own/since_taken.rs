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
//! ([`Hani::sizes_kept`]), and what a file opened sets
//! ([`Hani::numbers_set_by_a_file`]).

use super::{Hani, Owner};
use crate::app::MIN_RADIUS_MM;
use crate::app::picture_in_hand::Bench;

/// A tool's size and strength as they were when it came to hand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct First {
    pub owner: Owner,
    pub radius: f32,
    pub strength: f32,
}

/// How far apart, as a share of the larger, two numbers are that are not
/// the same number stepped up by a key and down again.
const SAME: f32 = 1.0e-4;

pub(in crate::app) fn differ(was: f32, now: f32) -> bool {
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
        self.owned.first.iter().find(|first| first.owner == owner).copied()
    }

    /// Note the numbers of the brush in hand, for a tool of it not noted
    /// since the brush was taken up.
    pub(super) fn note_the_first(&mut self) {
        let owners = self.brush_owners();
        for owner in [owners.radius, owners.strength] {
            if self.first(owner).is_none() {
                let own = self.own(owner);
                self.owned.first.push(First { owner, radius: own.radius, strength: own.strength });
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

    /// The live size and strength set by a file opened, and not by hand.
    pub(in crate::app) fn numbers_set_by_a_file(&mut self) {
        let of = self.owned.of;
        self.owned.first.retain(|first| first.owner != of.radius && first.owner != of.strength);
        self.note_the_first();
    }

    /// A size brought out held to what the lattice allows is `owner`'s from
    /// then on, and so what it is compared with is held down with it: a
    /// coarser lattice later gives neither back.
    pub(super) fn first_is_fitted(&mut self, owner: Owner) {
        let (least, most) = (MIN_RADIUS_MM, self.max_radius());
        for first in self.owned.first.iter_mut().filter(|first| first.owner == owner) {
            first.radius = first.radius.clamp(least, most);
        }
    }

    /// Whether the size of the brush in hand has been changed since it was
    /// taken up. A size the lattice holds down is compared as held.
    pub(in crate::app) fn size_moved(&self) -> bool {
        let owner = self.brush_owners().radius;
        self.first(owner).is_some_and(|first| {
            differ(self.fitted(first.radius), self.fitted(self.own(owner).radius))
        })
    }

    /// Whether its strength has.
    pub(in crate::app) fn strength_moved(&self) -> bool {
        let owner = self.brush_owners().strength;
        self.first(owner).is_some_and(|first| differ(first.strength, self.own(owner).strength))
    }

    /// `radius` as the document allows it.
    pub(in crate::app) fn fitted(&self, radius: f32) -> f32 {
        radius.clamp(MIN_RADIUS_MM, self.max_radius())
    }

    /// Make a change that takes a brush up again, *Revert*, and give it
    /// back the size and the strength it was taken up at, where it `says`
    /// none of its own: the size, then the strength.
    pub(in crate::app) fn taking_up_again(
        &mut self,
        says: (bool, bool),
        take_up: impl FnOnce(&mut Self),
    ) {
        let was = self.owned.first.clone();
        take_up(self);
        let owners = self.brush_owners();
        let of = |owner| was.iter().find(|first| first.owner == owner);
        if let Some(first) = of(owners.radius).filter(|_| !says.0) {
            let radius = self.fitted(first.radius);
            self.set_own(owners.radius, |own| own.radius = radius);
        }
        if let Some(first) = of(owners.strength).filter(|_| !says.1) {
            self.set_own(owners.strength, |own| own.strength = first.strength);
        }
        self.numbers_taken_up();
    }
}
