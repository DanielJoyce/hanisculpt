// SPDX-License-Identifier: AGPL-3.0-only

//! Copies of a field as bytes, and made again from them: for a test that
//! keeps them in a file between its processes (the brushes' slabs,
//! `app/swatch.rs`). As a meshing is kept (`kept_meshes.rs`): only for this
//! build on this machine, and refused where they are not wholly that.

use std::io::Read;

use glam::IVec3;

use crate::region::FieldRegion;

/// `regions` as bytes, which [`regions_read`] makes them again from.
pub fn regions_written(regions: &[FieldRegion]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for region in regions {
        let (lo, hi) = region.bounds();
        let count = (hi - lo + IVec3::ONE).as_i64vec3().element_product() as usize;
        bytes.extend_from_slice(bytemuck::cast_slice(&[lo.to_array(), hi.to_array()]));
        bytes.extend_from_slice(bytemuck::cast_slice(&region.layout().2[..count]));
    }
    bytes
}

/// The regions that the `left` bytes of `from` were written from
/// ([`regions_written`]); `None` if they are not wholly that.
pub fn regions_read(mut from: impl Read, mut left: u64) -> Option<Vec<FieldRegion>> {
    let mut regions = Vec::new();
    while left > 0 {
        let mut corners = [[0_i32; 3]; 2];
        from.read_exact(bytemuck::cast_slice_mut(&mut corners)).ok()?;
        let [lo, hi] = corners.map(IVec3::from_array);
        // Asked before the memory is, so that a corner gone wrong is refused
        // here and not after a vast allocation.
        let size = (hi.as_i64vec3() - lo.as_i64vec3()) + 1;
        let holds = size.x.checked_mul(size.y).and_then(|area| area.checked_mul(size.z))?;
        let bytes = u64::try_from(holds).ok()?.checked_mul(4)?.checked_add(24)?;
        left = left.checked_sub(bytes)?;
        if size.min_element() < 1 {
            return None;
        }
        let mut region = FieldRegion::new();
        from.read_exact(bytemuck::cast_slice_mut(region.resize(lo, hi))).ok()?;
        regions.push(region);
    }
    Some(regions)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Volume;
    use glam::Vec3;

    /// Regions are read as they were written, and bytes that are short, long
    /// or wrong at a corner are refused.
    #[test]
    fn regions_are_read_as_written_or_not_at_all() {
        let mut ball = Volume::new(0.5);
        ball.seed_sphere(Vec3::ZERO, 3.0);
        let copied = |lo: i32, hi: i32| {
            let mut region = FieldRegion::new();
            ball.snapshot(IVec3::splat(lo), IVec3::new(hi, hi + 1, hi + 2), &mut region);
            region
        };
        let regions = [copied(-8, 2), copied(0, 5)];
        let bytes = regions_written(&regions);
        let read = |bytes: &[u8]| regions_read(bytes, bytes.len() as u64);
        let again = read(&bytes).expect("regions");
        assert_eq!(again.len(), 2);
        for (one, other) in regions.iter().zip(&again) {
            assert_eq!(one.layout(), other.layout());
            assert_eq!(one.bounds(), other.bounds());
        }
        assert!(read(&bytes[..bytes.len() - 1]).is_none(), "short bytes were read");
        assert!(read(&[&bytes[..], b"more"].concat()).is_none(), "long bytes were read");
        // Its lowest corner past its highest, and as far below as there is.
        for corner in [i32::MAX, i32::MIN] {
            let mut wrong = bytes.clone();
            wrong[..4].copy_from_slice(&corner.to_ne_bytes());
            assert!(read(&wrong).is_none(), "a corner at {corner} was read");
        }
    }
}
