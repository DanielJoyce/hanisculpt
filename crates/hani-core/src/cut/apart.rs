// SPDX-License-Identifier: AGPL-3.0-only

//! One body taken apart into several, as one gesture (issue 191).
//!
//! Four operations do it: a split into loose parts and a split along the mask
//! (`split.rs`), a parting with keys (`part.rs`) and a ring cut (`sever.rs`).
//! Each says only what volumes the body becomes. What goes round that is here:
//! the copy they are made from, their meshes, their rows in the source's
//! place, and the one undo entry.
//!
//! None of the work is done on the document. [`Document::taking_apart`] copies
//! the body, another thread divides the copy, and [`Document::take_apart`] puts
//! what came of it in place, so that no window waits for the voxels
//! (`app/long_work.rs` in the application).

use glam::IVec3;

use crate::body::{Document, MAX_BODIES, MAX_NODES, NodeId};
use crate::mesh::MeshedAhead;
use crate::progress::{Steps, Stretch, Told};
use crate::project::name_that_fits;
use crate::undo::{Change, Entry};
use crate::volume::Volume;

/// The steps every way of dividing a body is told in.
const STEPS: usize = 1000;

/// A body to be taken apart, by a copy of it.
pub struct TakingApart {
    pub(super) source: NodeId,
    pub(super) volume: Volume,
    /// How many bodies of their own it may become, beside one of what is
    /// left. See `Document::rank_cap`.
    pub(super) room: usize,
}

/// Why a body stays in one piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Undivided {
    /// One side of what was to divide it has nothing on it.
    Misses,
    /// The cut does not go all the way round.
    NotRound,
}

/// What came of dividing a body.
pub type Division = Result<TakenApart, Undivided>;

/// The volumes a body becomes, for [`Document::take_apart`].
pub struct TakenApart {
    source: NodeId,
    /// Each with what is put after the source's name for its own.
    parts: Vec<(String, Volume)>,
    drawn: Option<MeshedAhead>,
}

/// A body taken apart.
pub struct Apart {
    /// The new bodies, in display order from where the source was.
    pub bodies: Vec<NodeId>,
    /// **ONE entry for the whole gesture**: `[NodeAdded x M, NodeRemoved
    /// {source}]`.
    ///
    /// # The order is the opposite of the one the plan asked for, and it has to
    /// be
    ///
    /// The first plan for it was `[NodeRemoved{source}, NodeAdded x M]`.
    /// That cannot be built and cannot be undone. It cannot be built because
    /// [`Document::remove`] refuses to take the last body and the body being
    /// split is usually the only one there is; and it cannot be undone because
    /// an entry is applied in reverse, so undo would take the outputs away one
    /// by one and hit that same refusal on the last of them, with the source
    /// not yet restored.
    ///
    /// Adding first and removing last has neither problem: the document never
    /// holds fewer than one body in either direction, and every recorded
    /// position is the position that row really occupied when the change was
    /// made.
    pub entry: Entry,
    /// The meshes of the bodies, if they were made ahead.
    pub drawn: Option<MeshedAhead>,
}

impl TakingApart {
    /// The copy.
    pub fn body(&self) -> &Volume {
        &self.volume
    }

    /// Divide it by `divide`, told in `telling`. `None` if it was stopped.
    pub(super) fn divided(
        self,
        telling: Stretch<'_>,
        divide: impl FnOnce(&Self, Told<'_>) -> Result<Vec<(String, Volume)>, Undivided>,
    ) -> Option<Division> {
        let steps = Steps::new(telling, STEPS);
        let parts = divide(&self, Some((&steps, STEPS)));
        steps.goes_on().then(|| {
            // One that found nothing to divide ended before its last step.
            steps.step(STEPS);
            parts.map(|parts| TakenApart { source: self.source, parts, drawn: None })
        })
    }
}

impl TakenApart {
    /// How many bodies it becomes.
    pub fn bodies(&self) -> usize {
        self.parts.len()
    }

    /// What they add to what a document is charged
    /// ([`crate::project::charged_body`]).
    pub fn charged(&self) -> u64 {
        self.parts.iter().map(|(_, volume)| crate::project::charged_body(volume).total()).sum()
    }

    /// The same with every brick meshed, with creases or without, or as it is
    /// for `None`: where the bodies are to be meshed once they are in place.
    /// `None` if it was stopped.
    pub fn meshed(mut self, cavity: Option<bool>, telling: Stretch<'_>) -> Option<Self> {
        if let Some(cavity) = cavity {
            let mut bodies: Vec<&mut Volume> =
                self.parts.iter_mut().map(|(_, volume)| volume).collect();
            self.drawn = Some(MeshedAhead::of_unnamed(&mut bodies, cavity, telling)?);
        }
        Some(self)
    }
}

impl Document {
    /// A body to be taken apart on another thread. `None` when the id names no
    /// body.
    ///
    /// Ask [`Document::split_guard`] or [`Document::split_masked_guard`] first:
    /// the source is held while its parts are built.
    pub fn taking_apart(&self, source: NodeId) -> Option<TakingApart> {
        let volume = self.volume(source)?.duplicated(IVec3::ZERO);
        Some(TakingApart { source, volume, room: self.rank_cap() })
    }

    /// Put the parts of a body in its place, named after it as it is called
    /// now. The first of them is in hand if the source was.
    ///
    /// `None` when the source has gone, or when rows made meanwhile have left
    /// no room for the parts beside it.
    #[contracts::debug_ensures(self.lattice_agrees())]
    pub fn take_apart(&mut self, apart: TakenApart) -> Option<Apart> {
        let TakenApart { source, parts, drawn } = apart;
        let at = self.index_of(source)?;
        let depth = self.nodes()[at].depth();
        let name = self.node(source)?.name.clone();
        if parts.is_empty()
            || self.body_count() + parts.len() > MAX_BODIES
            || self.node_count() + parts.len() > MAX_NODES
        {
            return None;
        }
        let mut changes = Vec::with_capacity(parts.len() + 1);
        let mut bodies = Vec::with_capacity(parts.len());
        for (offset, (label, volume)) in parts.into_iter().enumerate() {
            // Directly below the source, which is still in the document: see
            // `Apart::entry` for why the removal comes last.
            let position = at + 1 + offset;
            let label = format!("{name} {label}");
            let id = self.insert_body(position, depth, name_that_fits(&label), volume);
            changes.push(Change::NodeAdded { at: position, id });
            bodies.push(id);
        }
        let in_hand = self.active();
        let node = self.remove(at);
        changes.push(Change::NodeRemoved { at, node: Box::new(node) });
        if in_hand == source {
            self.set_active(bodies[0]);
        }
        let drawn = drawn.map(|drawn| drawn.named(&bodies));
        let entry = Entry::new(changes).with_hand_from(in_hand, self);
        Some(Apart { bodies, entry, drawn })
    }
}

/// Each operation in one go, for the tests of what it makes.
#[cfg(test)]
mod in_one_go {
    use super::*;
    use crate::part::{Key, PartPlan};
    use crate::progress::Progress;
    use crate::sever::Disc;
    use crate::split::SplitPlan;

    impl Document {
        fn in_one_go(
            &mut self,
            source: NodeId,
            divide: impl FnOnce(TakingApart, Stretch<'_>) -> Option<Division>,
        ) -> Result<Apart, Undivided> {
            let taking = self.taking_apart(source).expect("a body");
            let progress = Progress::default();
            let apart = divide(taking, progress.whole()).expect("nobody stopped it")?;
            Ok(self.take_apart(apart).expect("there is room for the parts"))
        }

        /// Of the body in hand.
        pub fn split(&mut self, plan: SplitPlan) -> Option<Apart> {
            self.in_one_go(self.active(), |taking, telling| taking.by_plan(&plan, telling)).ok()
        }

        pub fn split_masked(&mut self, source: NodeId) -> Option<Apart> {
            self.in_one_go(source, TakingApart::by_mask).ok()
        }

        pub fn part(&mut self, source: NodeId, plan: &PartPlan) -> Option<Apart> {
            self.in_one_go(source, |taking, telling| taking.by_plane(plan, telling)).ok()
        }

        pub fn sever(&mut self, source: NodeId, disc: &Disc) -> Result<Apart, Undivided> {
            self.sever_keyed(source, disc, &[])
        }

        pub fn sever_keyed(
            &mut self,
            source: NodeId,
            disc: &Disc,
            keys: &[Key],
        ) -> Result<Apart, Undivided> {
            self.in_one_go(source, |taking, telling| taking.by_disc(disc, keys, telling))
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;
    use crate::part::KeySpec;
    use crate::progress::Progress;
    use crate::sever::Disc;
    use crate::testing::voxels_that_differ;
    use crate::undo::{History, UndoOutcome};

    /// Two balls beside each other in one body, one of them masked, and a
    /// second body below it.
    fn two_balls() -> (Document, NodeId) {
        let mut doc = Document::new(0.25);
        let source = doc.active();
        let volume = doc.active_volume_mut();
        volume.seed_sphere(Vec3::ZERO, 12.0);
        volume.seed_sphere(Vec3::X * 40.0, 12.0);
        assert!(volume.base_coat([200, 40, 10]));
        for coord in volume.brick_coords().collect::<Vec<_>>() {
            if coord.origin().x > 60 {
                for at in 0..8 {
                    volume.mask_mut_unrecorded().write(coord.origin() + IVec3::splat(at), 255);
                }
            }
        }
        doc.insert_body(1, 0, "Below", Volume::new(0.25));
        (doc, source)
    }

    type Divide = fn(TakingApart, Stretch<'_>) -> Option<Division>;

    /// Every way, by what divides the body between its balls or through one.
    const WAYS: [(&str, Divide); 4] = [
        ("its parts", |taking, telling| {
            let plan = taking.walked(Progress::default().whole())?;
            taking.by_plan(&plan, telling)
        }),
        ("its mask", TakingApart::by_mask),
        ("a plane", |taking, telling| {
            let plane = crate::ClipPlane::new(Vec3::X * 2.0, Vec3::X).expect("a direction");
            let plan = taking.body().part_plan(plane, KeySpec::peg());
            taking.by_plane(&plan, telling)
        }),
        ("a disc", |taking, telling| {
            taking.by_disc(&Disc::round(Vec3::X * 2.0, Vec3::X, 14.0), &[], telling)
        }),
    ];

    /// What is worked out and not taken has done nothing to the document, and
    /// a stop anywhere in it gives nothing half made.
    #[test]
    fn nothing_changes_until_it_is_taken_and_a_stop_gives_nothing() {
        let (doc, source) = two_balls();
        let was = doc.volume(source).expect("a body").duplicated(IVec3::ZERO);
        for (way, divide) in WAYS {
            for at in [1, 300, 500, 800] {
                let progress = Progress::that_stops_at(at);
                let taking = doc.taking_apart(source).expect("a body");
                assert!(divide(taking, progress.whole()).is_none(), "{way}, stopped at {at}");
            }
            let progress = Progress::default();
            let taking = doc.taking_apart(source).expect("a body");
            let apart = divide(taking, progress.whole()).expect("nobody stopped it");
            assert_eq!(progress.thousandths(), 1000, "{way}");
            assert!(apart.is_ok_and(|apart| apart.bodies() >= 2), "{way} did not divide it");
            assert_eq!(voxels_that_differ(&was, doc.volume(source).expect("a body")).0, 0);
            assert_eq!(doc.body_count(), 2, "{way}");
        }
        let taking = doc.taking_apart(source).expect("a body");
        for at in [1, 500, 850] {
            let progress = Progress::that_stops_at(at);
            assert!(taking.walked(progress.whole()).is_none(), "the walk, stopped at {at}");
        }
    }

    fn halves(doc: &Document, source: NodeId) -> TakenApart {
        let taking = doc.taking_apart(source).expect("a body");
        let apart = taking.by_mask(Progress::default().whole()).expect("nobody stopped it");
        apart.expect("a half masked body divides")
    }

    /// Named after the source as it is called when they land, and in hand only
    /// if it was.
    #[test]
    fn the_parts_take_the_place_the_source_has_when_they_land() {
        for in_hand in [true, false] {
            let (mut doc, source) = two_balls();
            let below = doc.nodes()[1].id;
            let apart = halves(&doc, source);
            let mut meta = doc.meta(source).expect("a row");
            meta.name = "Head".to_string();
            doc.set_meta(&meta);
            if !in_hand {
                doc.set_active(below);
            }
            let apart = doc.take_apart(apart).expect("there is room");
            let names: Vec<_> = doc.nodes().iter().map(|node| node.name.as_str()).collect();
            assert_eq!(names, ["Head masked", "Head rest", "Below"]);
            assert_eq!(doc.active(), if in_hand { apart.bodies[0] } else { below });
        }
    }

    /// An undo puts the source back in hand and a redo the first part, by
    /// every way of dividing it (issue 802), whichever body has been taken in
    /// hand since; another in hand when it was divided stays so (issue 811).
    #[test]
    fn an_undo_puts_the_source_in_hand_and_a_redo_its_first_part() {
        let undo: fn(&mut History, &mut Document) = |history, doc| {
            let shown = vec![true; doc.node_count()];
            assert!(matches!(history.undo(doc, &shown), UndoOutcome::Applied(_)));
        };
        let redo: fn(&mut History, &mut Document) = |history, doc| {
            let shown = vec![true; doc.node_count()];
            assert!(matches!(history.redo(doc, &shown), UndoOutcome::Applied(_)));
        };
        for (way, divide) in WAYS {
            let (mut doc, source) = two_balls();
            let below = doc.nodes()[1].id;
            let taking = doc.taking_apart(source).expect("a body");
            let apart = divide(taking, Progress::default().whole()).expect("nobody stopped it");
            let Ok(apart) = apart else { panic!("{way} did not divide it") };
            let apart = doc.take_apart(apart).expect("there is room");
            let first = apart.bodies[0];
            assert_eq!(doc.active(), first, "{way}");
            let mut history = History::default();
            history.push(apart.entry);

            // Before any step has been taken back: the entry as it was made.
            doc.set_active(below);
            undo(&mut history, &mut doc);
            assert_eq!(doc.active(), source, "{way}, undone with another taken up since");
            redo(&mut history, &mut doc);
            assert_eq!(doc.active(), first, "{way}, redone after that");
            for turn in 0..2 {
                undo(&mut history, &mut doc);
                assert_eq!(doc.active(), source, "{way}, undone, turn {turn}");
                redo(&mut history, &mut doc);
                assert_eq!(doc.active(), first, "{way}, redone, turn {turn}");
            }

            let (mut doc, source) = two_balls();
            let below = doc.nodes()[1].id;
            doc.set_active(below);
            let taking = doc.taking_apart(source).expect("a body");
            let apart = divide(taking, Progress::default().whole()).expect("nobody stopped it");
            let Ok(apart) = apart else { panic!("{way} did not divide it") };
            let mut history = History::default();
            history.push(doc.take_apart(apart).expect("there is room").entry);
            for step in [undo, redo, undo] {
                step(&mut history, &mut doc);
                assert_eq!(doc.active(), below, "{way}, with another in hand all along");
            }
        }
    }

    /// The source gone, or its room: refused, with nothing changed.
    #[test]
    fn parts_with_no_place_are_not_taken() {
        let (mut doc, source) = two_balls();
        let apart = halves(&doc, source);
        doc.remove(0);
        assert!(doc.take_apart(apart).is_none());

        let (mut doc, source) = two_balls();
        let apart = halves(&doc, source);
        while doc.body_count() < MAX_BODIES - 1 {
            doc.add_body("Full", Volume::new(0.25));
        }
        assert!(doc.take_apart(apart).is_none());
        assert!(doc.volume(source).is_some() && doc.body_count() == MAX_BODIES - 1);
    }
}
