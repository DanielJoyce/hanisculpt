// SPDX-License-Identifier: AGPL-3.0-only

//! The meshes of bodies that are not in the document yet.
//!
//! Work done beside the window (`app/long_work.rs` in the application) ends
//! with bodies that take the place of the document's. Meshed once they are
//! there, the window waits for every brick of them. Nothing changes them
//! before that, so the thread that made them meshes them as well, and what is
//! left for the window is to hand the meshes on.

use rayon::prelude::*;

use super::{BrickMesh, KeptScratch};
use crate::body::NodeId;
use crate::brick::BrickCoord;
use crate::progress::{Steps, Stretch};
use crate::tally::{self, Part};
use crate::volume::Volume;

/// Every brick that was marked in some bodies, meshed.
pub struct MeshedAhead {
    /// Whether the meshes carry the cavity bytes creases are shaded by.
    pub cavity: bool,
    pub meshes: Vec<(NodeId, BrickCoord, BrickMesh)>,
}

impl MeshedAhead {
    /// Mesh what is marked in `bodies` and take the marks off, saying in
    /// `telling` how far it is. `None` if it was stopped.
    #[contracts::debug_ensures(ret.is_none() || telling.is_over())]
    pub fn of(
        bodies: &mut [(NodeId, &mut Volume)],
        cavity: bool,
        telling: Stretch<'_>,
    ) -> Option<Self> {
        let _meshing = tally::during(Part::Meshing);
        let mut marked = Vec::new();
        for (at, (_, volume)) in bodies.iter_mut().enumerate() {
            volume.drain_dirty(|coord| marked.push((at, coord)));
        }
        let bodies: Vec<(NodeId, &Volume)> =
            bodies.iter().map(|(body, volume)| (*body, &**volume)).collect();
        // One more, so that nothing to mesh is still a step.
        let steps = Steps::new(telling, marked.len() + 1);
        let meshes: Vec<_> = marked
            .par_iter()
            .filter(|_| steps.goes_on())
            .map_init(KeptScratch::take, |scratch, (at, coord)| {
                let (body, volume) = bodies[*at];
                let mut mesh = BrickMesh::default();
                volume.mesh_drawn(*coord, cavity, scratch, &mut mesh);
                steps.step(1);
                (body, *coord, mesh)
            })
            .collect();
        steps.step(1);
        steps.goes_on().then_some(Self { cavity, meshes })
    }

    /// [`MeshedAhead::of`] for bodies that have no row to go by yet: each goes
    /// by its place among them until [`MeshedAhead::named`] says whose it is.
    pub fn of_unnamed(
        bodies: &mut [&mut Volume],
        cavity: bool,
        telling: Stretch<'_>,
    ) -> Option<Self> {
        let mut bodies: Vec<(NodeId, &mut Volume)> =
            (0..).map(NodeId).zip(bodies.iter_mut().map(|volume| &mut **volume)).collect();
        Self::of(&mut bodies, cavity, telling)
    }

    /// The meshes of bodies that had no row, as those of `rows`, in their order.
    pub fn named(mut self, rows: &[NodeId]) -> Self {
        for (body, _, _) in &mut self.meshes {
            *body = rows[body.0 as usize];
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use glam::{IVec3, Vec3};

    use super::*;
    use crate::body::Document;
    use crate::progress::Progress;
    use crate::testing::{mesh_bytes, on_threads};

    /// Two balls, one with a mask and a layer over its paint.
    fn two_bodies() -> Document {
        let mut doc = Document::new(1.0);
        let first = doc.active_volume_mut();
        first.seed_sphere(Vec3::ZERO, 20.0);
        assert!(first.base_coat([200, 40, 10]));
        first.mask_mut_unrecorded().write(IVec3::new(20, 0, 0), 200);
        let mut second = Volume::new(1.0);
        second.seed_sphere(Vec3::new(90.0, 0.0, 0.0), 12.0);
        doc.add_body("Body 2", second);
        doc.mark_everything_dirty();
        doc
    }

    fn ahead(doc: &mut Document, cavity: bool, progress: &Progress) -> Option<MeshedAhead> {
        let ids: Vec<NodeId> = doc.bodies().map(|(id, _)| id).collect();
        let mut aside: Vec<(NodeId, Volume)> = ids
            .into_iter()
            .map(|id| (id, doc.volume(id).expect("a body").duplicated(IVec3::ZERO)))
            .collect();
        let mut bodies: Vec<_> = aside.iter_mut().map(|(id, volume)| (*id, volume)).collect();
        MeshedAhead::of(&mut bodies, cavity, progress.whole())
    }

    /// The very meshes the window makes of the same bodies in the document,
    /// with creases and without.
    #[test]
    fn they_are_the_meshes_the_document_gives() {
        for cavity in [false, true] {
            let mut doc = two_bodies();
            let progress = Progress::default();
            let ahead = ahead(&mut doc, cavity, &progress).expect("nobody stopped it");
            assert_eq!((ahead.cavity, progress.thousandths()), (cavity, 1000));

            let mut work = Vec::new();
            doc.take_dirty(&mut work);
            let mut meshes: Vec<BrickMesh> = work.iter().map(|_| BrickMesh::default()).collect();
            if cavity {
                doc.mesh_dirty_with_cavity(&work, &mut meshes);
            } else {
                doc.mesh_dirty(&work, &mut meshes);
            }
            let sorted = |mut all: Vec<(NodeId, [i32; 3], Vec<u8>)>| {
                all.sort();
                all
            };
            let ours =
                ahead.meshes.iter().map(|(id, at, mesh)| (*id, at.0.into(), mesh_bytes(mesh)));
            let theirs = work
                .iter()
                .zip(&meshes)
                .map(|((id, at), mesh)| (*id, at.0.into(), mesh_bytes(mesh)));
            assert!(sorted(ours.collect()) == sorted(theirs.collect()), "cavity: {cavity}");
        }
    }

    const THREADS: usize = 4;

    /// Each thread ends the brick it has in hand and begins no other. The
    /// last step, which is no brick's, is told all the same.
    #[test]
    fn a_stop_is_heard_between_two_bricks() {
        for at in [1, 300, 900] {
            let progress = Progress::that_stops_at(at);
            let stopped = on_threads(THREADS, || ahead(&mut two_bodies(), false, &progress));
            assert!(stopped.is_none(), "stopped at {at}");
            let past = progress.told_past_the_stop();
            assert!(past <= THREADS + 1, "stopped at {at}, and {past} steps were told after");
        }
    }
}
