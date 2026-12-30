// SPDX-License-Identifier: AGPL-3.0-only

//! What the application's start reads of the ball it seeds (issue 631): its
//! bounds ([`Volume::surface_bounds`]), and which bricks are known to have no
//! surface before their apron is gathered. Each is held to the plain way: the
//! bounds to a voxel at a time, and the bricks to the apron itself. The ball
//! ([`Volume::seed_sphere`]) is held to the distance it is made from.

use glam::{IVec3, Vec3};
use proptest::prelude::*;

use super::apron_straddles_zero;
use crate::brick::{APRON_HALO, BRICK_DIM, Brick, BrickCoord, INSIDE, NARROW_BAND, OUTSIDE};
use crate::mesh::{BrickMesh, MeshScratch};
use crate::testing::float_in;
use crate::volume::Volume;

/// Every voxel of the bricks a body stores.
fn voxels(volume: &Volume) -> impl Iterator<Item = (IVec3, f32)> + '_ {
    volume.bricks.iter().flat_map(|(coord, brick)| {
        let origin = coord.origin();
        (0..BRICK_DIM.pow(3)).map(move |index| {
            let (x, y, z) =
                (index % BRICK_DIM, index / BRICK_DIM % BRICK_DIM, index / BRICK_DIM / BRICK_DIM);
            (origin + IVec3::new(x as i32, y as i32, z as i32), brick.get(x, y, z))
        })
    })
}

/// [`Volume::surface_bounds`], a voxel at a time.
fn bounds_by_voxel(volume: &Volume) -> Option<(Vec3, Vec3)> {
    let (mut lo, mut hi) = (IVec3::MAX, IVec3::MIN);
    for (voxel, value) in voxels(volume) {
        if value.abs() < NARROW_BAND {
            (lo, hi) = (lo.min(voxel), hi.max(voxel));
        }
    }
    (lo != IVec3::MAX).then(|| (volume.voxel_position(lo), volume.voxel_position(hi)))
}

/// Every brick of the ball at `centre` is asked and answered as its gathered
/// apron answers, and the answer is counted: how many of the bricks to mesh
/// have no voxels of their own, and how many of those needed the gather.
fn gathered_for_nothing(volume: &mut Volume) -> (usize, usize) {
    let mut scratch = MeshScratch::new();
    let mut coords = Vec::new();
    volume.mark_everything_dirty();
    volume.take_dirty(&mut coords);
    let (mut plain, mut gathered) = (0, 0);
    for coord in coords {
        let none = volume.neighbourhood_has_no_surface(coord);
        volume.gather_apron(coord, &mut scratch.apron);
        let crosses = apron_straddles_zero(scratch.apron.samples());
        assert!(!(none && crosses), "{coord:?} has a surface and was said to have none");
        if !matches!(volume.brick(coord), Some(Brick::Dense(_))) {
            plain += 1;
            gathered += usize::from(!none && !crosses);
        }
    }
    (plain, gathered)
}

/// The starting ball: no brick without voxels of its own has its apron
/// gathered to find that there is nothing in it.
#[test]
fn no_empty_brick_round_the_starting_ball_is_gathered() {
    let mut volume = Volume::new(0.25);
    volume.seed_sphere(Vec3::ZERO, 30.0);
    assert_eq!(gathered_for_nothing(&mut volume), (552, 0));
}

/// A hollow of one voxel at exactly nought in the solid is meshed: nought is
/// not negative to the mesher, so there is a surface round it, and the gate
/// before the mesher let it go by (issue 643).
#[test]
fn a_voxel_at_nought_in_the_solid_is_meshed() {
    let mut volume = Volume::new(1.0);
    for index in 0..27 {
        let at = IVec3::new(index % 3, index / 3 % 3, index / 9) - IVec3::ONE;
        volume.insert_brick(BrickCoord(at), Brick::Uniform(INSIDE));
    }
    write(&mut volume, IVec3::splat(7), INSIDE, 0.0);
    let (mut scratch, mut mesh) = (MeshScratch::new(), BrickMesh::default());
    volume.mesh_brick(BrickCoord::new(0, 0, 0), &mut scratch, &mut mesh);
    let mut asked = BrickMesh::default();
    let coord = BrickCoord::new(0, 0, 0);
    crate::mesh::mesh_apron(&scratch.apron, coord, 1.0, &mut scratch.surface_nets, &mut asked);
    // A vertex in each cell round the voxel, and a quad for each edge from it.
    assert_eq!((asked.vertices.len(), asked.triangle_count()), (8, 12));
    assert_eq!((&mesh.vertices, &mesh.indices), (&asked.vertices, &asked.indices));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// A ball anywhere, of any size, at any voxel size: each voxel is its
    /// distance from the surface to the bit, as `Vec3::distance` has it, the
    /// bounds are those of its voxels, and no empty brick is gathered.
    #[test]
    fn a_ball_and_its_bounds_are_what_a_voxel_at_a_time_gives(
        centre in prop::array::uniform3(float_in(-20.0..20.0)),
        voxels_across in float_in(1.0..40.0),
        voxel_size in float_in(0.05..2.0),
    ) {
        let (centre, radius) = (Vec3::from_array(centre), voxels_across * voxel_size);
        let mut volume = Volume::new(voxel_size);
        volume.seed_sphere(centre, radius);
        for (voxel, value) in voxels(&volume) {
            let distance = (voxel.as_vec3() * voxel_size).distance(centre) - radius;
            let wanted = (distance / voxel_size).clamp(INSIDE, OUTSIDE);
            prop_assert_eq!(value.to_bits(), wanted.to_bits(), "{}: {} not {}", voxel, value, wanted);
        }
        prop_assert_eq!(volume.surface_bounds(), bounds_by_voxel(&volume));
        prop_assert_eq!(gathered_for_nothing(&mut volume).1, 0);
    }

    /// The bounds of a few voxels of the band, anywhere in a few bricks,
    /// are those voxels': one alone, or on a brick's face.
    #[test]
    fn the_bounds_of_a_few_voxels_are_those_voxels(
        at in prop::collection::vec(prop::array::uniform3(-40i32..40), 0..6),
        value in prop::sample::select(vec![-2.9f32, -0.5, 0.0, 0.5, 2.9, 3.0, -3.0]),
    ) {
        let mut volume = Volume::new(0.5);
        for voxel in &at {
            write(&mut volume, IVec3::from_array(*voxel), OUTSIDE, value);
        }
        prop_assert_eq!(volume.surface_bounds(), bounds_by_voxel(&volume));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// A brick with no voxels of its own, solid or empty, among neighbours of
    /// its sign, with one voxel of one of them of another sign or nought: it
    /// is said to have no surface exactly when that voxel is not one its
    /// apron reads.
    #[test]
    fn one_voxel_beside_an_empty_brick_is_seen_where_its_apron_reads(
        step in prop::array::uniform3(-1i32..=1).prop_filter("the brick itself", |s| *s != [0; 3]),
        // How far past the brick's face, on an axis stepped along: most often
        // in the first layer, which the apron reads, or the one after it.
        past in prop::array::uniform3(prop_oneof![
            4 => Just(1i32),
            2 => Just(2i32),
            1 => 3i32..=32,
        ]),
        beside in prop::array::uniform3(0i32..32),
        solid in any::<bool>(),
        nought in any::<bool>(),
    ) {
        let own = if solid { INSIDE } else { OUTSIDE };
        let odd = if nought { 0.0 } else { -own };
        let mut volume = Volume::new(1.0);
        for z in -1..=1 {
            for y in -1..=1 {
                for x in -1..=1 {
                    if solid {
                        volume.insert_brick(BrickCoord::new(x, y, z), Brick::Uniform(INSIDE));
                    }
                }
            }
        }
        let (reach, last) = (APRON_HALO as i32, BRICK_DIM as i32 - 1);
        let voxel = IVec3::from_array(std::array::from_fn(|axis| match step[axis] {
            -1 => -past[axis],
            0 => beside[axis],
            _ => last + past[axis],
        }));
        write(&mut volume, voxel, own, odd);
        let read = voxel.cmpge(IVec3::splat(-reach)).all()
            && voxel.cmple(IVec3::splat(last + reach)).all();
        prop_assert_eq!(volume.neighbourhood_has_no_surface(BrickCoord::new(0, 0, 0)), !read);
    }
}

/// Write one voxel, in a brick of its own voxels filled with `rest` if there
/// is none there yet.
fn write(volume: &mut Volume, voxel: IVec3, rest: f32, value: f32) {
    let coord = BrickCoord::containing(voxel);
    let mut brick = match volume.take_brick(coord) {
        Some(brick @ Brick::Dense(_)) => brick,
        _ => Brick::dense_filled(rest),
    };
    let local = voxel - coord.origin();
    let at = crate::brick::brick_index(local.x as usize, local.y as usize, local.z as usize);
    brick.make_dense()[at] = value;
    volume.insert_brick(coord, brick);
}
