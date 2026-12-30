// SPDX-License-Identifier: AGPL-3.0-only

//! A boolean group's result drawn in its rows' paint, as a bake would leave
//! it, rather than in clay.
//!
//! Asked for by the maintainer on 2026-11-28, of the boolean groups'
//! not-done list: "continue on those gaps". A result is a field and
//! nothing else (`combine.rs`), so it meshed bare. Its paint and its finish
//! are worked out here, at the vertices of each brick as it is meshed, from the rows: the
//! base's paint, then each added row's where that row has material, which
//! is what [`crate::Document::bake_boolean`] does to the voxels (a merge's
//! `union_paint_from`, `paint/joined.rs`); a cut or a kept face is
//! bare, as a bake leaves it. A nested combining folder stands for its own
//! result's paint, worked out the same way; a plain folder for the union of
//! its shown children's.
//!
//! Nothing is stored: the result's field is built and kept as before, and
//! its paint read from the rows each time a brick of it is meshed, which is
//! as often as the rows change.
//!
//! What `body.rs` holds for this: the mesher's lookup hands a result here
//! (`mesh_one`).

use glam::IVec3;

use crate::body::{Document, Node, NodeId};
use crate::brick::BrickCoord;
use crate::combine::BoolOp;
use crate::mesh::{BrickMesh, MeshScratch, within_cells};
use crate::paint::field::{self, BARE, Rgba};
use crate::paint::finish;
use crate::volume::corners::{CORNERS, corners_at_cells};

/// What a cell's eight voxels look like, in the order of [`CORNERS`]: their
/// paint, and the finish on it. The voxels, and not what a vertex among them
/// is drawn with, since a bake is of voxels: a vertex across the edge of a
/// row's paint is a blend of two rows', as it is of the baked body.
#[derive(Clone, Copy)]
struct Look {
    rgba: [Rgba; 8],
    finish: [Rgba; 8],
}

impl Look {
    const BARE: Self = Self { rgba: [BARE; 8], finish: [BARE; 8] };
}

impl Document {
    /// Mesh one brick of a combining folder's result, painted from its rows,
    /// with its cavity bytes if creases are shown.
    pub(crate) fn mesh_result(
        &self,
        folder: NodeId,
        coord: BrickCoord,
        cavity: bool,
        scratch: &mut MeshScratch,
        out: &mut BrickMesh,
    ) {
        let Some(result) = self.boolean_result(folder) else {
            out.clear();
            return;
        };
        result.mesh_drawn(coord, cavity, scratch, out);
        if out.vertices.is_empty()
            || !self.any_body_under(folder, |volume| {
                !volume.display_paint().is_empty() || volume.shows_a_finish()
            })
        {
            return;
        }
        within_cells(scratch.apron.samples(), &scratch.surface_nets, &mut scratch.within);
        let looks = self.row_looks(folder, coord, &out.cells);
        let at = || looks.iter().zip(scratch.within.iter().copied());
        out.paint = at().map(|(look, within)| field::blended(look.rgba, within)).collect();
        if self.any_body_under(folder, crate::Volume::shows_a_finish) {
            out.finish = at().map(|(look, within)| finish::blended(look.finish, within)).collect();
            finish::none_if_bare(&mut out.finish);
        }
        debug_assert_eq!(out.paint.len(), out.vertices.len());
    }

    /// Whether any body in a folder is so.
    fn any_body_under(&self, folder: NodeId, so: impl Fn(&crate::Volume) -> bool) -> bool {
        self.subtree_of(folder)
            .is_some_and(|range| self.nodes()[range].iter().filter_map(Node::volume).any(so))
    }

    /// The rows a folder's look is made of, first to last, and how each
    /// joins.
    fn rows_of(&self, folder: NodeId) -> Vec<(NodeId, BoolOp)> {
        if self.combines(folder) {
            return self.operands(folder);
        }
        let shown = |child: &NodeId| self.node(*child).is_some_and(|node| node.visible);
        let children = self.children_of(folder).into_iter().filter(shown);
        children.map(|child| (child, BoolOp::Add)).collect()
    }

    /// What a row looks like at the corners of each of `cells`: a body as it
    /// is drawn by itself ([`crate::Volume::mesh_brick`]), a combining folder
    /// the fold of its rows', a plain folder the union of its shown
    /// children's.
    fn row_looks(&self, id: NodeId, coord: BrickCoord, cells: &[IVec3]) -> Vec<Look> {
        let mut looks = vec![Look::BARE; cells.len()];
        let Some(node) = self.node(id) else {
            return looks;
        };
        if let Some(volume) = node.volume() {
            let mut at = 0;
            corners_at_cells(volume.display_paint().bricks(), coord, cells, |corners| {
                looks[at].rgba = corners;
                at += 1;
            });
            if volume.shows_a_finish() {
                let mut at = 0;
                corners_at_cells(volume.layers().finish().bricks(), coord, cells, |corners| {
                    looks[at].finish = corners;
                    at += 1;
                });
            }
            return looks;
        }
        for (index, (row, op)) in self.rows_of(id).into_iter().enumerate() {
            match (index, op) {
                // The base: its paint, all of it.
                (0, _) => looks = self.row_looks(row, coord, cells),
                // An added row's where it has material and is painted.
                (_, BoolOp::Add) => {
                    let theirs = self.row_looks(row, coord, cells);
                    for ((look, theirs), cell) in looks.iter_mut().zip(theirs).zip(cells) {
                        for (corner, step) in CORNERS.into_iter().enumerate() {
                            let (rgba, finish) = (theirs.rgba[corner], theirs.finish[corner]);
                            if (rgba, finish) != (BARE, BARE)
                                && self.row_has_material_at(row, *cell + step)
                            {
                                (look.rgba[corner], look.finish[corner]) = (rgba, finish);
                            }
                        }
                    }
                }
                // A cut or kept face is bare: what was painted stays where
                // the base still is.
                (_, BoolOp::Cut | BoolOp::Keep) => {}
            }
        }
        looks
    }

    /// Whether a row has material at a voxel: a body, a combining folder's
    /// result, or any shown row of a plain folder.
    fn row_has_material_at(&self, id: NodeId, voxel: IVec3) -> bool {
        if let Some(volume) = self.volume(id).or_else(|| self.boolean_result(id)) {
            return volume.has_material_at(voxel);
        }
        self.rows_of(id).into_iter().any(|(row, _)| self.row_has_material_at(row, voxel))
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;
    use crate::combine::BoolState;
    use crate::volume::Volume;

    fn ball(centre: Vec3, radius: f32) -> Volume {
        crate::primitive::build(crate::PrimitiveKind::Sphere, 0.5, centre, radius)
    }

    /// A paint laid over the whole of a body.
    fn painted(mut volume: Volume, rgba: Rgba) -> Volume {
        volume.edit_paint(IVec3::splat(-200), IVec3::splat(200), |_, _, _, _| rgba);
        volume
    }

    /// A red ball, a blue ball added at its side, a bare one cutting the
    /// other side.
    fn group() -> (Document, NodeId) {
        let mut doc = Document::new(0.5);
        let first = doc.active();
        doc.replace_volume(first, painted(ball(Vec3::ZERO, 6.0), [200, 0, 0, 255]));
        let boss = painted(ball(Vec3::new(6.0, 0.0, 0.0), 4.0), [0, 0, 200, 255]);
        let second = doc.add_body("Boss", boss);
        let third = doc.add_body("Hole", ball(Vec3::new(-6.0, 0.0, 0.0), 3.0));
        let (folder, _) = doc.group(first, "Pair").expect("room for a folder");
        doc.move_to_folder(second, Some(folder)).expect("moved");
        doc.move_to_folder(third, Some(folder)).expect("moved");
        doc.set_bool_state(folder, BoolState { combines: true, ..BoolState::default() });
        doc.set_bool_state(third, BoolState { op: BoolOp::Cut, ..BoolState::default() });
        let mut dirty = Vec::new();
        doc.refresh_booleans(&mut dirty);
        (doc, folder)
    }

    /// The paint at the vertex nearest a point, over the bricks that
    /// `mesh` meshes.
    fn nearest(
        coords: &[BrickCoord],
        at: Vec3,
        mesh: impl Fn(BrickCoord, &mut MeshScratch, &mut BrickMesh),
    ) -> Rgba {
        let mut scratch = MeshScratch::default();
        let mut best = (f32::MAX, [0; 4]);
        for coord in coords {
            let mut out = BrickMesh::default();
            mesh(*coord, &mut scratch, &mut out);
            assert_eq!(out.paint.len(), out.vertices.len());
            for (vertex, paint) in out.vertices.iter().zip(&out.paint) {
                let distance = Vec3::from(vertex.position).distance(at);
                if distance < best.0 {
                    best = (distance, *paint);
                }
            }
        }
        best.1
    }

    /// A result shows its rows' metal, chrome and varnish, and what its bake
    /// holds is drawn the same: they were lost in both (issue 243).
    #[test]
    fn a_result_has_the_finishes_its_bake_has() {
        use crate::paint::Finish;
        use crate::paint::layers::{Blend, LayerMeta};
        use crate::paint::stroke::Pigment;
        let (mut doc, folder) = group();
        let base = doc.children_of(folder)[0];
        let boss = doc.children_of(folder)[1];
        let volume = doc.volume_mut(boss).expect("the added ball");
        let meta = volume.layers().metas()[0].clone();
        volume.set_layer_meta(0, LayerMeta { metal: true, ..meta });
        let volume = doc.volume_mut(base).expect("the base");
        volume.add_layer("Varnish", Blend::Varnish).expect("room");
        volume.coat(Pigment { finish: Finish::Gloss, ..Pigment::PLAIN });
        let mut dirty = Vec::new();
        doc.refresh_booleans(&mut dirty);
        doc.take_dirty(&mut dirty);

        let finish_at = |doc: &Document, id: NodeId, at: Vec3| {
            let volume = doc.volume(id).or_else(|| doc.boolean_result(id)).expect("a field");
            let work: Vec<(NodeId, BrickCoord)> =
                volume.brick_coords().map(|coord| (id, coord)).collect();
            let mut out = vec![BrickMesh::default(); work.len()];
            doc.mesh_dirty(&work, &mut out);
            let vertices = out.iter().flat_map(|mesh| {
                let bare = std::iter::repeat([0; 4]);
                mesh.vertices.iter().zip(mesh.finish.iter().copied().chain(bare))
            });
            let far = |vertex: &crate::Vertex| Vec3::from(vertex.position).distance(at);
            let nearest = vertices.min_by(|one, other| far(one.0).total_cmp(&far(other.0)));
            nearest.expect("a surface").1
        };
        let places = [Vec3::new(0.0, 6.0, 0.0), Vec3::new(10.0, 0.0, 0.0), Vec3::NEG_X * 3.0];
        let live = places.map(|at| finish_at(&doc, folder, at));
        assert!(live[0][2] > 200 && live[0][0] == 0, "the varnished base: {:?}", live[0]);
        assert!(live[1][0] > 200 && live[1][2] == 0, "the metal ball: {:?}", live[1]);
        assert!(live[2][0] == 0 && live[2][2] < 50, "the cut face: {:?}", live[2]);
        let _ = doc.bake_boolean(folder).expect("baked");
        doc.take_dirty(&mut dirty);
        assert_eq!(places.map(|at| finish_at(&doc, base, at)), live, "the bake draws another");
    }

    /// The base's paint where it shows, an added row's where it shows, a
    /// cut face bare; and the bake leaves the same paint where it shows.
    #[test]
    fn a_result_is_painted_as_its_bake_would_be() {
        let (mut doc, folder) = group();
        let coords: Vec<BrickCoord> =
            doc.boolean_result(folder).expect("a result").brick_coords().collect();
        let live = |at| {
            nearest(&coords, at, |coord, scratch, out| {
                doc.mesh_result(folder, coord, false, scratch, out)
            })
        };
        let top = Vec3::new(0.0, 6.0, 0.0);
        let far = Vec3::new(10.0, 0.0, 0.0);
        let (base, boss) = (live(top), live(far));
        assert!(base[0] > 150 && base[2] < 50, "the base's top: {base:?}");
        assert!(boss[2] > 150 && boss[0] < 50, "the added ball's far side: {boss:?}");
        let face = live(Vec3::new(-3.0, 0.0, 0.0));
        assert!(face[3] < 50, "the cut face inside the base: {face:?}");

        let _ = doc.bake_boolean(folder).expect("baked");
        let baked = doc.volume(doc.active()).expect("the baked body");
        let coords: Vec<BrickCoord> = baked.brick_coords().collect();
        for (at, before) in [(top, base), (far, boss)] {
            let after =
                nearest(&coords, at, |coord, scratch, out| baked.mesh_brick(coord, scratch, out));
            assert_eq!(after, before, "the bake and the live result differ at {at}");
        }
    }
}
