// SPDX-License-Identifier: AGPL-3.0-only

//! What each tool was left at as itself, and what the settings file was last
//! given of it (issue 588): what is to be kept between runs, and whether it is
//! other than what is kept (`app/tool_own/between_runs.rs`).
//!
//! # As itself
//!
//! A kept brush of Clay's kind is Clay in a run, and its numbers are Clay's
//! from the moment it is taken up. It has a file of its own for them, so while
//! it is in hand nothing is noted for Clay ([`Hani::is_plain`]): what is kept
//! is what Clay had when it was last in hand as Clay. The mask is always
//! itself, and so is the size of a row of stamps or a cable that the kept
//! brush says nothing of, since no other brush has them.
//!
//! # Other than what is kept
//!
//! Each tool has two sets of numbers here: what the file was given last, or
//! what the start read of it, and what the tool has. A value is written where
//! the two differ and nowhere else. A tool that is only taken up starts with
//! the numbers in hand ([`Owner::first`]), which nobody set on it, and so the
//! two are the same and nothing is written; but for its strength, which starts
//! at its kind's own whatever is in hand, and is another only by a hand or by
//! the kept brush it was in hand as before.
//!
//! The first value set on a tool the file has nothing of has all of them
//! written ([`Plain::is_new`]). With its strength alone, a falloff it started
//! with from Draw would be whatever Draw's is by the next start, and not the
//! one it was left with.

use hani_core::BrushKind;

use super::{Hani, Own, Owner};
use crate::ui::Spec;

/// A tool that has been in hand as itself, or that the file has.
#[derive(Debug, Clone, Copy)]
pub(super) struct Plain {
    pub owner: Owner,
    /// What the file has of it, as far as this run knows.
    pub given: Own,
    /// What it has.
    pub has: Own,
    /// Whether it has a size of its own over the document in place. Until
    /// then the size in both is nobody's.
    pub sized: bool,
    /// Whether the file has no line of its falloff, flat middle or strength.
    pub is_new: bool,
}

impl Plain {
    /// It has this size, and nothing is to be written for it.
    pub(super) fn is_sized_at(&mut self, radius: f32) {
        self.given.radius = radius;
        self.has.radius = radius;
        self.sized = true;
    }

    /// Whether its size is another than the file was given, over a document
    /// whose sizes are `spec`: one that only that holds down is not.
    pub(super) fn size_is_set(&self, spec: Spec) -> bool {
        self.sized && spec.held(self.given.radius) != spec.held(self.has.radius)
    }
}

impl Hani {
    /// `owner` as the start leaves it, which is what the file has of it, or
    /// what a tool that `is_new` there starts with.
    pub(super) fn plain_as_read(&mut self, owner: Owner, is_new: bool) {
        let own = self.own(owner);
        let sized = self.has_a_size(owner);
        self.owned.plain.retain(|plain| plain.owner != owner);
        self.owned.plain.push(Plain { owner, given: own, has: own, sized, is_new });
    }

    /// Note what the brush in hand has, and the mask where it is, if each is in
    /// hand as itself. At the end of a message, with nothing half changed.
    pub(super) fn note_the_plain(&mut self) {
        if self.owned.held {
            return;
        }
        let (brush, live) = (self.brush_owners(), self.owned.of.falloff);
        self.note_plain(brush.falloff);
        if brush.radius != brush.falloff {
            self.note_plain(brush.radius);
        }
        if live != brush.falloff {
            self.note_plain(live);
        }
    }

    fn note_plain(&mut self, owner: Owner) {
        let (own, sized) = (self.own(owner), self.has_a_size(owner));
        let at = self.owned.plain.iter().position(|plain| plain.owner == owner);
        // Asked first, since it is so after nearly every message, and what is
        // in hand is looked for on the whole palette.
        if at.is_some_and(|at| {
            let Plain { has, sized: was, .. } = self.owned.plain[at];
            was == sized
                && has == Own { radius: if sized { own.radius } else { has.radius }, ..own }
        }) || !self.is_plain(owner)
        {
            return;
        }
        let at = at.unwrap_or_else(|| {
            let given = Own { strength: owner.first(own).strength, ..own };
            self.owned.plain.push(Plain { owner, given, has: own, sized: false, is_new: true });
            self.owned.plain.len() - 1
        });
        let plain = &mut self.owned.plain[at];
        plain.has = Own { radius: plain.has.radius, ..own };
        if sized && !plain.sized {
            plain.is_sized_at(own.radius);
        } else if sized {
            plain.has.radius = own.radius;
        }
    }

    /// Whether `owner` has a size of its own over the document in place.
    fn has_a_size(&self, owner: Owner) -> bool {
        self.owned.of.radius == owner || self.owned.has_kept(owner)
    }

    /// Whether what `owner` has now is its own, and not that of a kept brush in
    /// hand. The brush of a family's own name is that family's, as it came or
    /// as the person saved it.
    fn is_plain(&self, owner: Owner) -> bool {
        let part = self.studio.under_part.as_ref().filter(|_| self.part_over_a_brush());
        let from = part.map_or(&self.kept_as.from, |under| &under.from);
        let classic = || {
            let at = self.in_hand_as_at(from.as_deref(), self.brush.kind);
            at.is_none_or(|at| {
                let name = &self.studio.presets.palette()[at].0.name;
                BrushKind::ALL.iter().any(|kind| kind.label() == name)
            })
        };
        match owner {
            Owner::Mask => true,
            Owner::StampRow | Owner::Cable => self.kept_says().0.is_none() || classic(),
            Owner::Brush(_) | Owner::Paint(..) => classic(),
        }
    }
}
