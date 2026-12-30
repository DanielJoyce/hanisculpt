// SPDX-License-Identifier: AGPL-3.0-only

//! A meshing as bytes, and made again from them: for a test that keeps
//! meshes in a file between its processes (the application's starting ball,
//! `app/starting_ball.rs`, issue 840).
//!
//! **Only for this build, on this machine.** The arrays go as they are in
//! memory, in the machine's byte order, and whoever keeps the bytes keeps
//! with them what says which build made them. Bytes that are short, long or
//! wrong at their head are refused, never trusted: [`meshes_read`] says
//! `None` and the reader meshes again.
//!
//! **The bodies are not kept.** A test names the body the meshes are read
//! for, as it would have named the one it meshed.

use glam::IVec3;

use crate::body::NodeId;
use crate::brick::BrickCoord;
use crate::mesh::{BrickMesh, MeshedAhead};

/// What the bytes begin with: what they are, and the layout's version.
const HEAD: &[u8; 8] = b"HMESHES1";

/// `meshed` as bytes, which [`meshes_read`] makes it again from.
pub fn meshes_written(meshed: &MeshedAhead) -> Vec<u8> {
    let MeshedAhead { cavity, meshes } = meshed;
    let mut bytes = HEAD.to_vec();
    bytes.push(u8::from(*cavity));
    bytes.extend_from_slice(&(meshes.len() as u64).to_le_bytes());
    for (_, coord, mesh) in meshes {
        // Taken apart by name, as `mesh_bytes` does, so that a field added to
        // a mesh does not compile until it is kept here too.
        let BrickMesh { vertices, indices, cells, mask, paint, finish, cavity } = mesh;
        bytes.extend_from_slice(bytemuck::bytes_of(&coord.0.to_array()));
        let arrays: [&[u8]; 7] = [
            bytemuck::cast_slice(vertices),
            bytemuck::cast_slice(indices),
            bytemuck::cast_slice(cells),
            mask,
            bytemuck::cast_slice(paint),
            bytemuck::cast_slice(finish),
            cavity,
        ];
        for array in arrays {
            bytes.extend_from_slice(&(array.len() as u64).to_le_bytes());
        }
        for array in arrays {
            bytes.extend_from_slice(array);
        }
    }
    bytes
}

/// The meshing `bytes` were written from ([`meshes_written`]), each mesh of
/// it for `body`; `None` if they are not wholly that.
pub fn meshes_read(bytes: &[u8], body: NodeId) -> Option<MeshedAhead> {
    let mut at = Reading(bytes);
    if at.take(HEAD.len())? != HEAD {
        return None;
    }
    let cavity = match at.take(1)? {
        [0] => false,
        [1] => true,
        _ => return None,
    };
    let count = usize::try_from(u64::from_le_bytes(at.take(8)?.try_into().ok()?)).ok()?;
    // No more meshes than the bytes left could hold, so that a count gone
    // wrong is refused here and not after a vast allocation.
    let mut meshes = Vec::with_capacity(count.min(at.0.len() / (12 + 7 * 8)));
    for _ in 0..count {
        let coord: [i32; 3] = bytemuck::pod_read_unaligned(at.take(12)?);
        let mut lengths = [0usize; 7];
        for length in &mut lengths {
            *length = usize::try_from(u64::from_le_bytes(at.take(8)?.try_into().ok()?)).ok()?;
        }
        let [vertices, indices, cells, mask, paint, finish, cavity] = lengths;
        let mesh = BrickMesh {
            vertices: at.array(vertices)?,
            indices: at.array(indices)?,
            cells: at.array::<[i32; 3]>(cells)?.into_iter().map(IVec3::from_array).collect(),
            mask: at.take(mask)?.to_vec(),
            paint: at.array(paint)?,
            finish: at.array(finish)?,
            cavity: at.take(cavity)?.to_vec(),
        };
        meshes.push((body, BrickCoord(IVec3::from_array(coord)), mesh));
    }
    at.0.is_empty().then_some(MeshedAhead { cavity, meshes })
}

/// What is left of the bytes being read.
struct Reading<'a>(&'a [u8]);

impl<'a> Reading<'a> {
    /// The next `count` bytes, if there are so many.
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        if count > self.0.len() {
            return None;
        }
        let (taken, rest) = self.0.split_at(count);
        self.0 = rest;
        Some(taken)
    }

    /// The next `bytes` bytes as an array of `T`, if they are a whole number
    /// of them. Copied, for the bytes need not be aligned for `T`.
    fn array<T: bytemuck::Pod>(&mut self, bytes: usize) -> Option<Vec<T>> {
        if !bytes.is_multiple_of(size_of::<T>()) {
            return None;
        }
        let taken = self.take(bytes)?;
        let mut array = vec![T::zeroed(); bytes / size_of::<T>()];
        bytemuck::cast_slice_mut::<T, u8>(&mut array).copy_from_slice(taken);
        Some(array)
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;
    use crate::progress::Progress;
    use crate::testing::mesh_bytes;
    use crate::volume::Volume;

    /// A small ball, meshed, with its cavity, across the eight bricks about
    /// the origin. A ball not painted or masked has no mask, paint or finish
    /// at its vertices, so each mesh is given some, a different byte at each:
    /// what is kept is bytes, and every array of a mesh is kept.
    fn meshed() -> MeshedAhead {
        let mut ball = Volume::new(0.5);
        ball.seed_sphere(Vec3::ZERO, 12.0);
        ball.mark_everything_dirty();
        let mut meshed =
            MeshedAhead::of(&mut [(NodeId(3), &mut ball)], true, Progress::default().whole())
                .expect("nobody stops it");
        let surfaced = meshed.meshes.iter().filter(|(_, _, mesh)| !mesh.is_empty()).count();
        assert!(surfaced >= 8, "{surfaced} meshes have a surface");
        for (_, _, mesh) in &mut meshed.meshes {
            let byte = |at: usize, by: usize| (at * by % 251) as u8;
            let count = mesh.vertices.len();
            mesh.mask = (0..count).map(|at| byte(at, 3)).collect();
            mesh.paint =
                (0..count).map(|at| [byte(at, 5), byte(at, 7), byte(at, 11), 255]).collect();
            mesh.finish = (0..count).map(|at| [byte(at, 13), 0, byte(at, 17), 1]).collect();
            let BrickMesh { vertices, indices, cells, mask, paint, finish, cavity } = &*mesh;
            let lengths = [vertices.len(), indices.len(), cells.len(), mask.len(), paint.len()];
            let full =
                lengths.into_iter().chain([finish.len(), cavity.len()]).all(|length| length > 0);
            assert!(full || mesh.is_empty(), "a mesh with a surface has an empty array");
        }
        meshed
    }

    /// Each mesh as what it is drawn from, with its brick and body.
    fn drawn(meshed: &MeshedAhead) -> Vec<(NodeId, [i32; 3], Vec<u8>)> {
        let meshes = meshed.meshes.iter();
        meshes.map(|(body, coord, mesh)| (*body, coord.0.to_array(), mesh_bytes(mesh))).collect()
    }

    /// Read back, a meshing is the meshing written, mesh for mesh and byte for
    /// byte, for the body it is read for.
    #[test]
    fn a_meshing_read_back_is_the_one_written() {
        let meshed = meshed();
        let read = meshes_read(&meshes_written(&meshed), NodeId(7)).expect("it is refused");
        let for_seven =
            drawn(&meshed).into_iter().map(|(_, coord, bytes)| (NodeId(7), coord, bytes));
        assert_eq!(drawn(&read), for_seven.collect::<Vec<_>>());
        assert_eq!(read.cavity, meshed.cavity);

        let flat = MeshedAhead { cavity: false, meshes: Vec::new() };
        let read = meshes_read(&meshes_written(&flat), NodeId(0)).expect("an empty one is refused");
        assert!(!read.cavity && read.meshes.is_empty());
    }

    /// Bytes cut short at any point, with one more at the end, or with a
    /// different head are refused, and none of them panics.
    #[test]
    fn bytes_that_are_not_wholly_a_meshing_are_refused() {
        let written = meshes_written(&meshed());
        for end in (0..written.len()).step_by(997).chain([written.len() - 1]) {
            assert!(meshes_read(&written[..end], NodeId(0)).is_none(), "cut at {end} was read");
        }
        let mut longer = written.clone();
        longer.push(0);
        assert!(meshes_read(&longer, NodeId(0)).is_none(), "one byte more was read");
        let mut other = written.clone();
        other[HEAD.len() - 1] = b'0';
        assert!(meshes_read(&other, NodeId(0)).is_none(), "another version was read");
        let mut vast = written;
        vast[HEAD.len() + 1..HEAD.len() + 9].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(meshes_read(&vast, NodeId(0)).is_none(), "a count past the bytes was read");
    }
}
