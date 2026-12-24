// SPDX-License-Identifier: AGPL-3.0-only

//! The sampler held to a plain reading of the field, a voxel at a time, to
//! the bit, and to the lookups it promises.

use std::cell::Cell;

use glam::{IVec3, Vec3};
use proptest::prelude::*;

use crate::brick::{BRICK_DIM, Brick, BrickCoord, INSIDE, OUTSIDE};
use crate::testing::Noise;
use crate::volume::{Sampler, Volume, lerp};

thread_local! {
    /// Bricks a sampler has looked up in the volume's map on this thread.
    pub(super) static LOOKUPS: Cell<usize> = const { Cell::new(0) };
}

/// Lookups made by `read`.
fn lookups_in(read: impl FnOnce()) -> usize {
    let before = LOOKUPS.with(Cell::get);
    read();
    LOOKUPS.with(Cell::get) - before
}

/// A brick of noise between the band's ends.
fn noisy(seed: u64) -> Brick {
    let mut noise = Noise::seeded(seed);
    let mut brick = Brick::dense_filled(0.0);
    for value in brick.make_dense().iter_mut() {
        // The band's width in 65536 steps, from one end to the other.
        let part = (noise.next() >> 48) as f32 / 65535.0;
        *value = INSIDE + (OUTSIDE - INSIDE) * part;
    }
    brick
}

/// What a brick of the lattice is: absent, one value, or noise.
#[derive(Debug, Clone, Copy)]
enum Kind {
    Absent,
    Uniform(f32),
    Dense(u64),
}

fn kind() -> impl Strategy<Value = Kind> {
    prop_oneof![
        Just(Kind::Absent),
        Just(Kind::Uniform(INSIDE)),
        Just(Kind::Uniform(OUTSIDE)),
        (INSIDE..OUTSIDE).prop_map(Kind::Uniform),
        any::<u64>().prop_map(Kind::Dense),
        any::<u64>().prop_map(Kind::Dense),
    ]
}

fn brick_of(kind: Kind) -> Option<Brick> {
    match kind {
        Kind::Absent => None,
        Kind::Uniform(value) => Some(Brick::Uniform(value)),
        Kind::Dense(seed) => Some(noisy(seed)),
    }
}

/// The bricks of a lattice three a side about the origin.
const SIDE: i32 = 3;

fn coord_at(index: usize) -> BrickCoord {
    let index = index as i32;
    BrickCoord::new(index % SIDE - 1, index / SIDE % SIDE - 1, index / (SIDE * SIDE) - 1)
}

/// A volume of the bricks `kinds` say, and, with `rewritten`, a stroke
/// open in which those bricks have been written over: absent bricks made
/// present, present ones changed or taken out.
fn volume_of(voxel: f32, kinds: &[Kind], rewritten: &[(usize, Kind)]) -> Volume {
    let mut volume = Volume::new(voxel);
    for (index, kind) in kinds.iter().enumerate() {
        if let Some(brick) = brick_of(*kind) {
            volume.insert_brick(coord_at(index), brick);
        }
    }
    if !rewritten.is_empty() {
        volume.begin_stroke();
        for (index, kind) in rewritten {
            let coord = coord_at(*index % kinds.len());
            volume.record_for_undo(coord);
            match brick_of(*kind) {
                Some(brick) => volume.insert_brick(coord, brick),
                None => drop(volume.take_brick(coord)),
            }
        }
    }
    volume
}

/// Where along one axis of a brick a point is, in voxels from the brick's
/// origin: inside it, across its high face or its low one, or on a voxel.
fn along() -> impl Strategy<Value = f32> {
    let last = BRICK_DIM as f32 - 1.0;
    prop_oneof![
        (0.0f32..last),
        (0.0f32..1.0).prop_map(move |part| last + part),
        Just(last),
        Just(0.0),
        (0.0f32..1.0).prop_map(|part| -part),
        (0..BRICK_DIM as i32).prop_map(|voxel| voxel as f32),
    ]
}

/// A point in or about the lattice: in a brick of it, or in one out of it
/// (a brick from -2 to 2 on each axis, where the lattice is -1 to 1), in
/// world units.
fn point(voxel: f32) -> impl Strategy<Value = Vec3> {
    (-2i32..=2, -2i32..=2, -2i32..=2, along(), along(), along()).prop_map(
        move |(bx, by, bz, x, y, z)| {
            let origin = BrickCoord::new(bx, by, bz).origin().as_vec3();
            (origin + Vec3::new(x, y, z)) * voxel
        },
    )
}

fn voxel_size() -> impl Strategy<Value = f32> {
    prop_oneof![
        Just(1.0f32),
        Just(0.25),
        Just(0.1),
        Just(0.37),
        crate::testing::float_in(0.01..2.0)
    ]
}

/// A case: a voxel size, the lattice's bricks, the bricks a stroke wrote
/// over, and the points read.
type Case = (f32, Vec<Kind>, Vec<(usize, Kind)>, Vec<Vec3>);

/// A volume and the points read of it, near each other and not.
fn case() -> impl Strategy<Value = Case> {
    voxel_size().prop_flat_map(|voxel| {
        (
            Just(voxel),
            prop::collection::vec(kind(), (SIDE * SIDE * SIDE) as usize),
            prop::collection::vec((0usize..27, kind()), 0..6),
            prop::collection::vec(
                prop_oneof![
                    point(voxel),
                    // A step from a point, as a march or a walk takes.
                    (point(voxel), -1.5f32..1.5, -1.5f32..1.5, -1.5f32..1.5)
                        .prop_map(move |(at, x, y, z)| at + Vec3::new(x, y, z) * voxel),
                ],
                1..64,
            ),
        )
    })
}

/// The field between its voxels, by the definition: the eight voxels round
/// `point`, each asked of `voxel_at`, blended in x, then y, then z. What the
/// volume did itself until its reads went through a sampler (issue 650).
fn plain(volume: &Volume, voxel_at: fn(&Volume, IVec3) -> f32, point: Vec3) -> f32 {
    let grid = point / volume.voxel_size();
    let base = grid.floor();
    let part = grid - base;
    let low = base.as_ivec3();
    let at = |x, y, z| voxel_at(volume, low + IVec3::new(x, y, z));
    let along_x = |y, z| lerp(at(0, y, z), at(1, y, z), part.x);
    let along_y = |z| lerp(along_x(0, z), along_x(1, z), part.y);
    lerp(along_y(0), along_y(1), part.z)
}

/// The normal by the definition: central differences of [`plain`] a voxel
/// to either side, and `Vec3::Y` where the field is flat.
fn plain_gradient(volume: &Volume, voxel_at: fn(&Volume, IVec3) -> f32, point: Vec3) -> Vec3 {
    let step = volume.voxel_size();
    let across = |axis: Vec3| {
        plain(volume, voxel_at, point + axis * step) - plain(volume, voxel_at, point - axis * step)
    };
    Vec3::new(across(Vec3::X), across(Vec3::Y), across(Vec3::Z)).try_normalize().unwrap_or(Vec3::Y)
}

/// The same bits, or both not numbers: which of the many values that
/// are not numbers comes of a point that is not one (its sign among them)
/// is the compiler's choice of the order of two operands, and differs
/// between the two reads in places (the review of pull request 264: about
/// one read in five hundred of those it made at such points). No caller
/// can tell them apart.
fn same(a: f32, b: f32) -> bool {
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}

fn same_way(a: Vec3, b: Vec3) -> bool {
    same(a.x, b.x) && same(a.y, b.y) && same(a.z, b.z)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// One sampler kept over every point, the volume's own reads, which make
    /// one for each, and the plain reading: the same bits, of the field as it
    /// is and as it was before the open stroke.
    #[test]
    fn a_sampler_reads_what_the_voxels_say_to_the_bit(
        (voxel, kinds, rewritten, points) in case()
    ) {
        let volume = volume_of(voxel, &kinds, &rewritten);
        let mut kept = volume.sampler();
        let mut kept_before = volume.sampler_before();
        for point in &points {
            let point = *point;
            let want = plain(&volume, Volume::sample_voxel, point);
            prop_assert!(same(kept.sample(point), want), "kept, at {}", point);
            prop_assert!(same(volume.sample_world(point), want), "fresh, at {}", point);
            let want = plain_gradient(&volume, Volume::sample_voxel, point);
            prop_assert!(same_way(kept.gradient(point), want), "gradient, at {}", point);
            prop_assert!(same_way(volume.gradient_world(point), want), "fresh gradient, at {}", point);

            let want = plain(&volume, Volume::sample_voxel_before, point);
            prop_assert!(same(kept_before.sample(point), want), "before, at {}", point);
            prop_assert!(same(volume.sample_world_before(point), want), "fresh before, at {}", point);
            let want = plain_gradient(&volume, Volume::sample_voxel_before, point);
            prop_assert!(same_way(kept_before.gradient(point), want), "gradient before, at {}", point);
            prop_assert!(same_way(volume.gradient_world_before(point), want), "fresh gradient before, at {}", point);

            let coord = BrickCoord::containing((point / voxel).floor().as_ivec3());
            prop_assert_eq!(kept.fill(coord), volume.brick_fill(coord), "fill at {}", point);
        }
    }
}

/// A point that is not a number reads as the plain reading reads it.
#[test]
fn a_point_that_is_not_a_number_reads_as_the_voxels_say() {
    let volume = volume_of(0.5, &[Kind::Dense(7); 27], &[]);
    for point in [Vec3::NAN, Vec3::new(f32::NAN, 1.0, 1.0), Vec3::new(1.0, 1.0, f32::NAN)] {
        assert!(same(volume.sample_world(point), plain(&volume, Volume::sample_voxel, point)));
        let want = plain_gradient(&volume, Volume::sample_voxel, point);
        assert!(same_way(volume.gradient_world(point), want));
    }
}

/// What the sampler promises of its lookups, on a worked fixture: a read
/// whose voxels are all in the brick it keeps looks nothing up, one in
/// another single brick looks that one up, and one across a face looks up
/// the brick on the far side and keeps the one it had.
#[test]
fn a_read_in_the_brick_kept_looks_nothing_up() {
    let kinds: Vec<Kind> = (0..27).map(|index| Kind::Dense(index as u64)).collect();
    let volume = volume_of(1.0, &kinds, &[]);
    let mut sampler = volume.sampler();
    let middle = Vec3::splat(16.25);
    let read = |sampler: &mut Sampler<'_>, at: Vec3| lookups_in(|| _ = sampler.sample(at));

    assert_eq!(read(&mut sampler, middle), 1, "the first read finds its brick");
    assert_eq!(read(&mut sampler, middle + Vec3::splat(3.0)), 0);
    assert_eq!(lookups_in(|| _ = sampler.gradient(middle)), 0, "a gradient in one brick");
    // The next brick over, all in it.
    assert_eq!(read(&mut sampler, middle + Vec3::X * 32.0), 1);
    assert_eq!(read(&mut sampler, middle + Vec3::X * 33.0), 0);
    // Across the face back to the first brick: the far side once.
    assert_eq!(read(&mut sampler, Vec3::new(31.5, 16.25, 16.25)), 1, "across a face");
    // And the brick kept is still the second.
    assert_eq!(read(&mut sampler, middle + Vec3::X * 34.0), 0);
    // Across a corner of eight bricks: all eight fresh, and the seven not
    // kept by a sampler that keeps the first.
    let corner = Vec3::splat(31.5);
    assert_eq!(read(&mut volume.sampler(), corner), 8, "a fresh sampler");
    let mut sampler = volume.sampler();
    sampler.sample(middle);
    assert_eq!(read(&mut sampler, corner), 7);
    // A sampler whose first read is across a corner keeps the brick of the
    // cell's first voxel, so the next read in that brick looks nothing up.
    let mut sampler = volume.sampler();
    assert_eq!(read(&mut sampler, corner), 8);
    assert_eq!(read(&mut sampler, middle), 0, "the first read across a corner kept no brick");
}

/// A sampler of the field as it was reads a brick the stroke wrote as it
/// was before, including one that was not there.
#[test]
fn a_sampler_of_the_field_before_reads_the_stroke_s_record() {
    let mut kinds = vec![Kind::Uniform(INSIDE); 27];
    kinds[13] = Kind::Absent;
    let volume = volume_of(1.0, &kinds, &[(13, Kind::Uniform(INSIDE)), (14, Kind::Absent)]);
    let middle = Vec3::splat(16.25);
    assert_eq!(volume.sampler().sample(middle), INSIDE);
    assert_eq!(volume.sampler_before().sample(middle), OUTSIDE, "it was not there");
    let next = middle + Vec3::X * 32.0;
    assert_eq!(volume.sampler().sample(next), OUTSIDE, "taken out");
    assert_eq!(volume.sampler_before().sample(next), INSIDE);
}
