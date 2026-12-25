// SPDX-License-Identifier: AGPL-3.0-only

//! Bodies of a document written in copies of them, to take their place.
//!
//! An operation that would hold the window copies the bodies it writes
//! ([`Volume::to_write_aside`]), writes the copies on another thread inside a
//! stroke, as it would have written the bodies, and meshes there what it
//! changed. The document then takes all of them at once
//! ([`Document::take_written`]), with the one undo entry the stroke recorded.
//! A copy shares its voxels with the body it is of, so what is held twice is
//! what was written, which the undo entry holds as well.

use glam::IVec3;

use crate::body::{Document, NodeId, Taken};
use crate::mesh::MeshedAhead;
use crate::progress::Stretch;
use crate::volume::Volume;

/// Copies of bodies, written, and their meshes if those were made ahead.
pub struct Written {
    bodies: Vec<(NodeId, Volume)>,
    drawn: Option<MeshedAhead>,
}

impl Written {
    /// From copies made by [`Volume::to_write_aside`], each with the body it is
    /// of.
    pub fn new(bodies: Vec<(NodeId, Volume)>) -> Self {
        Self { bodies, drawn: None }
    }

    /// The bodies as they are written.
    pub(crate) fn bodies(&self) -> impl Iterator<Item = (NodeId, &Volume)> {
        self.bodies.iter().map(|(id, volume)| (*id, volume))
    }

    /// The same with what was changed meshed, with creases or without, or as it
    /// is for `None`: where the bodies are to be meshed once they are taken.
    /// `None` if it was stopped.
    pub fn meshed(mut self, cavity: Option<bool>, telling: Stretch<'_>) -> Option<Self> {
        if let Some(cavity) = cavity {
            let mut bodies: Vec<_> =
                self.bodies.iter_mut().map(|(id, volume)| (*id, volume)).collect();
            self.drawn = Some(MeshedAhead::of(&mut bodies, cavity, telling)?);
        }
        Some(self)
    }
}

impl Volume {
    /// A copy to be written in this body's place: [`Volume::duplicated`] with
    /// no brick marked, so that only what is written to it is meshed again.
    #[contracts::debug_ensures(ret.dirty_count() == 0)]
    pub fn to_write_aside(&self) -> Volume {
        let mut copy = self.duplicated(IVec3::ZERO);
        copy.drain_dirty(|_| {});
        copy
    }
}

impl Document {
    /// Put bodies written in copies of this document's own in their places.
    ///
    /// The layer in hand is the one it is now: that is a choice, which may have
    /// been made since the copy, and no change to the body.
    #[contracts::debug_requires(
        written.bodies.iter().all(|(id, _)| self.volume(*id).is_some()),
        "written in place of a body that is not here"
    )]
    #[contracts::debug_ensures(self.lattice_agrees())]
    pub fn take_written(&mut self, written: Written) -> Taken {
        let Written { bodies, drawn } = written;
        let mut replaced = Vec::with_capacity(bodies.len());
        for (id, mut volume) in bodies {
            if let Some(was) = self.volume_mut(id) {
                volume.stands_for(was);
            }
            replaced.extend(self.replace_volume(id, volume));
        }
        Taken { drawn, replaced }
    }
}

#[cfg(test)]
mod tests {
    use glam::{Vec2, Vec3};

    use super::*;
    use crate::clip::ClipPlane;
    use crate::merge::MergeTarget;
    use crate::paint::layers::Blend;
    use crate::progress::Progress;
    use crate::sweep::{Cutter, Frame, Projection, Side, Sweep};
    use crate::testing::voxels_that_differ;

    /// Two balls that meet, the upper with a mask and a second layer of paint.
    /// Large where a stop is timed by their bricks, and small elsewhere.
    fn two_bodies(radius: f32) -> (Document, NodeId, NodeId) {
        let mut doc = Document::new(0.25);
        let target = doc.active();
        doc.active_volume_mut().seed_sphere(Vec3::ZERO, radius);
        let mut upper = Volume::new(0.25);
        upper.seed_sphere(Vec3::X * radius * 0.6, radius);
        assert!(upper.base_coat([200, 40, 10]));
        upper.add_layer("Shade", Blend::Normal);
        assert!(upper.base_coat([10, 40, 200]));
        for coord in upper.brick_coords().collect::<Vec<_>>() {
            upper.mask_mut_unrecorded().write(coord.origin(), 200);
        }
        let source = doc.insert_body(0, 0, "Upper", upper);
        (doc, source, target)
    }

    /// In each of a union's loops: the field, the mask, the layers put
    /// together and the paint.
    #[test]
    fn a_stop_of_a_merge_is_heard_in_every_loop() {
        let (doc, source, _) = two_bodies(20.0);
        for at in [1, 50, 110, 250, 390, 420, 600, 840, 870, 950] {
            let progress = Progress::that_stops_at(at);
            let merging = doc.merging(source).expect("there is a body below");
            assert!(merging.merged(progress.whole()).is_none(), "at {at}");
            assert!(progress.thousandths() <= at + 20, "{at}: on to {}", progress.thousandths());
        }
    }

    /// By planes, and by a sweep; in the first body it reaches and the second.
    #[test]
    fn a_stop_of_a_cut_is_heard_in_every_loop() {
        let (doc, _, _) = two_bodies(20.0);
        let plane = ClipPlane::new(Vec3::X * 5.0, Vec3::X).expect("a direction");
        let outline = [Vec2::new(-30.0, -30.0), Vec2::new(5.0, -30.0), Vec2::new(5.0, 30.0)];
        let frame = Frame::new(Vec3::ZERO, [Vec3::X, Vec3::Y, Vec3::Z]).expect("a frame");
        let sweep = Sweep::new(&outline, frame, Projection::Swept, Side::Outside, None)
            .expect("a triangle");
        for cutter in [Cutter::Planes(vec![plane]), Cutter::Sweep(sweep)] {
            for at in [1, 200, 450, 550, 900] {
                let progress = Progress::that_stops_at(at);
                let cutting = doc.cutting(vec![cutter.clone()], &[true, true]);
                assert!(cutting.cut(progress.whole()).is_none(), "at {at}");
                assert!(progress.thousandths() <= at + 60, "{at}: to {}", progress.thousandths());
            }
        }
    }

    /// A merge begun, worked out and not taken has done nothing to the bodies.
    #[test]
    fn nothing_changes_until_it_is_taken() {
        let (mut doc, source, target) = two_bodies(5.0);
        let was = doc.volume(target).expect("a body").duplicated(IVec3::ZERO);
        let merged = doc.merging(source).and_then(|m| m.merged(Progress::default().whole()));
        let live = doc.volume(target).expect("a body");
        assert_eq!(voxels_that_differ(&was, live).0, 0);
        let (outcome, taken) = doc.take_merged(merged.expect("nobody stopped it")).expect("below");
        assert!(outcome.bricks > 0 && doc.volume(source).is_none());
        assert_eq!(taken.replaced.len(), 1);
        assert_eq!(voxels_that_differ(&was, &taken.replaced[0]).0, 0);
        assert!(voxels_that_differ(&was, doc.volume(target).expect("a body")).0 > 0);
    }

    /// An outline rearranged meanwhile: the body below is another one now.
    #[test]
    fn a_merge_is_not_taken_where_the_target_is_not_below_any_more() {
        let (mut doc, source, target) = two_bodies(5.0);
        let merged = doc.merging(source).and_then(|m| m.merged(Progress::default().whole()));
        doc.insert_body(1, 0, "Between", Volume::new(0.25));
        assert_ne!(doc.merge_target(source), MergeTarget::Body(target));
        assert!(doc.take_merged(merged.expect("nobody stopped it")).is_none());
        assert_eq!(doc.body_count(), 3);
    }

    /// The layer in hand and the marks not meshed yet are the body's own, and
    /// go over to the copy that takes its place.
    #[test]
    fn a_copy_takes_over_what_is_of_the_body() {
        let (mut doc, source, _) = two_bodies(5.0);
        let mut copy = doc.volume(source).expect("a body").to_write_aside();
        copy.begin_stroke();
        copy.clip(ClipPlane::new(Vec3::X * 6.0, Vec3::X).expect("a direction"));
        copy.end_stroke();
        let changed = copy.dirty_count();
        let live = doc.volume_mut(source).expect("a body");
        live.drain_dirty(|_| {});
        live.set_active_layer(0);
        live.mark_dirty_voxel_range(IVec3::splat(-900), IVec3::splat(-900));
        let marked = live.dirty_count();
        assert!(changed > 0 && marked > 0);
        doc.take_written(Written::new(vec![(source, copy)]));
        let landed = doc.volume(source).expect("a body");
        assert_eq!(landed.layers().active(), 0);
        assert_eq!(landed.dirty_count(), changed + marked);
    }
}
