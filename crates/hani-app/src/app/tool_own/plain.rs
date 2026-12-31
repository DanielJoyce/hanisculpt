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
//! what the start read of it, and what the tool has. Of a tool the file has a
//! line of, a value is written where the two differ and nowhere else.
//!
//! A tool taken up in this run that the file has no line of is written whole,
//! though nothing was set on it ([`Plain::is_new`]). It started with the
//! numbers in hand ([`Owner::first`]), which are another tool's, and those
//! will be others by the next start. Whether there is a line is asked of the
//! file as it is written, so that a copy of the application which only took
//! the tool up says nothing over what another copy set on it. The size has its
//! place in the row of the sizes by the same rule ([`Plain::placed`]).
//!
//! Of the tool in hand at a start nothing is written until it is set: it has
//! what the palette gives it, and will at the next start too.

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
    /// Whether nothing is to be written for its having one: it is in the row
    /// of the sizes, or was offered to it, or the start gave it one.
    pub placed: bool,
    /// Whether it was taken up in this run, with the numbers in hand, and the
    /// file was not offered them yet.
    pub is_new: bool,
}

impl Plain {
    /// It has this size, which nobody set by hand: whether the row of the
    /// sizes has it is `placed`.
    pub(super) fn is_sized_at(&mut self, radius: f32, placed: bool) {
        self.given.radius = radius;
        self.has.radius = radius;
        self.sized = true;
        self.placed = placed;
    }

    /// Whether its size is another than the file was given, over a document
    /// whose sizes are `spec`: one that only that holds down is not.
    pub(super) fn size_is_set(&self, spec: Spec) -> bool {
        self.sized && spec.held(self.given.radius) != spec.held(self.has.radius)
    }
}

impl Hani {
    /// `owner` as the start leaves it, which is what the file has of it, or
    /// what a tool that is not there starts with.
    pub(super) fn plain_as_read(&mut self, owner: Owner) {
        let own = self.own(owner);
        let sized = self.has_a_size(owner);
        self.owned.plain.retain(|plain| plain.owner != owner);
        self.owned.plain.push(Plain {
            owner,
            given: own,
            has: own,
            sized,
            placed: true,
            is_new: false,
        });
    }

    /// Note what the brush in hand has, and the mask where it is, if each is in
    /// hand as itself, and say whether it is other than was noted. At the end
    /// of a message, with nothing half changed.
    pub(super) fn note_the_plain(&mut self) -> bool {
        if self.owned.held {
            return false;
        }
        let (brush, live) = (self.brush_owners(), self.owned.of.falloff);
        let mut other = self.note_plain(brush.falloff);
        if brush.radius != brush.falloff {
            other |= self.note_plain(brush.radius);
        }
        if live != brush.falloff {
            other |= self.note_plain(live);
        }
        other
    }

    fn note_plain(&mut self, owner: Owner) -> bool {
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
            return false;
        }
        let at = at.unwrap_or_else(|| {
            self.owned.plain.push(Plain {
                owner,
                given: own,
                has: own,
                sized: false,
                placed: false,
                is_new: true,
            });
            self.owned.plain.len() - 1
        });
        let plain = &mut self.owned.plain[at];
        plain.has = Own { radius: plain.has.radius, ..own };
        if sized && !plain.sized {
            plain.is_sized_at(own.radius, false);
        } else if sized {
            plain.has.radius = own.radius;
        }
        true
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
