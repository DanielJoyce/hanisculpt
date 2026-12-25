// SPDX-License-Identifier: AGPL-3.0-only

//! What is in the pool's buffers, read back, against the meshes that were
//! put there (issue 723).

use proptest::prelude::*;
use rustc_hash::FxHashMap;

use super::*;
use crate::staging::Road;
use crate::testing::device_or_skip;

/// Room in one pair of the small pools here. Eight pairs of it are run out of
/// by about thirty of the larger meshes.
const VERTICES: u64 = GRANULARITY * 8;
const INDICES: u64 = GRANULARITY * 24;

/// A part that holds one or two of the meshes here, and not the largest.
const PART: u64 = 48 << 10;

/// One thing that happens to a pool.
#[derive(Debug, Clone)]
enum Step {
    /// A mesh of so many vertices and triangles, its bytes told apart from
    /// every other's by `seed`. `signals` gives it a cavity, paint and a
    /// finish.
    Put {
        key: SlotKey,
        vertices: usize,
        triangles: usize,
        seed: u32,
        signals: bool,
    },
    /// The surface leaves the block.
    Empty(SlotKey),
    /// The second is drawn with what the first has, or with nothing.
    HandOn(SlotKey, SlotKey),
    Forget(NodeId),
    Reset,
    /// The end of a frame.
    Draw,
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let key = || {
        (0..3_u32, 0..14_i32)
            .prop_map(|(body, x)| SlotKey { body: NodeId(body), coord: BrickCoord::new(x, 0, 0) })
    };
    let step = prop_oneof![
        24 => (key(), 3..1100_usize, 1..1500_usize, any::<u32>(), any::<bool>()).prop_map(
            |(key, vertices, triangles, seed, signals)| {
                Step::Put { key, vertices, triangles, seed, signals }
            }
        ),
        4 => key().prop_map(Step::Empty),
        8 => (key(), 0..3_u32).prop_map(|(from, body)| {
            Step::HandOn(from, SlotKey { body: NodeId(body), ..from })
        }),
        1 => (0..3_u32).prop_map(|body| Step::Forget(NodeId(body))),
        1 => Just(Step::Reset),
        3 => Just(Step::Draw),
    ];
    prop::collection::vec(step, 1..90)
}

fn mesh_of(vertices: usize, triangles: usize, seed: u32, signals: bool) -> BrickMesh {
    let number = |at: usize| (at as u32 ^ seed).wrapping_mul(0x9E37_79B9);
    let four = |at: usize| number(at).to_le_bytes();
    let with = |count: usize| if signals { count } else { 0 };
    BrickMesh {
        vertices: (0..vertices)
            .map(|at| Vertex {
                position: [0, 1, 2].map(|axis| number(at * 6 + axis) as f32),
                normal: [3, 4, 5].map(|axis| number(at * 6 + axis) as f32),
            })
            .collect(),
        indices: (0..triangles * 3).map(|at| number(at) % vertices as u32).collect(),
        cells: Vec::new(),
        mask: (0..vertices).map(|at| four(at)[0]).collect(),
        cavity: (0..with(vertices)).map(|at| four(at)[1]).collect(),
        paint: (0..with(vertices)).map(|at| four(at + 7)).collect(),
        finish: (0..with(vertices)).map(|at| four(at + 11)).collect(),
    }
}

/// Every byte of a buffer of the pool.
fn read(device: &wgpu::Device, queue: &wgpu::Queue, buffer: &wgpu::Buffer) -> Vec<u8> {
    let copy = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("read back"),
        size: buffer.size(),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_buffer_to_buffer(buffer, 0, &copy, 0, buffer.size());
    queue.submit([encoder.finish()]);
    copy.map_async(wgpu::MapMode::Read, .., |mapped| mapped.expect("the copy maps"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("the device answers");
    copy.get_mapped_range(..).to_vec()
}

/// The pool holds the blocks of `expected` and no other, and the card has
/// their meshes to the bit.
fn holds(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pool: &MeshPool,
    expected: &FxHashMap<SlotKey, BrickMesh>,
) {
    pool.send_uploads();
    assert_eq!(pool.stats().bricks, expected.len(), "the blocks that are held");
    let pairs: Vec<[Vec<u8>; 3]> = pool
        .buffers
        .iter()
        .map(|pair| {
            [&pair.vertices, &pair.indices, &pair.attributes]
                .map(|buffer| read(device, queue, buffer))
        })
        .collect();
    for (&key, mesh) in expected {
        let (pair, slot) = pool.find(key).expect("the block has a slot");
        let [vertices, indices, attributes] = &pairs[pair as usize];
        let first = slot.vertices.offset as usize;

        let these: &[u8] = bytemuck::cast_slice(&mesh.vertices);
        assert!(vertices[first * 24..].starts_with(these), "the vertices of {key:?}");

        let start = slot.indices.offset as usize * 4;
        assert_eq!(slot.index_count as usize, mesh.indices.len());
        for (at, index) in mesh.indices.iter().enumerate() {
            let there = &indices[start + at * 4..][..4];
            let there = u32::from_le_bytes(there.try_into().expect("four bytes"));
            assert_eq!(there, index + first as u32, "index {at} of {key:?}");
        }

        for at in 0..mesh.vertices.len() {
            let there = &attributes[(first + at) * 12..][..12];
            let or_none = |bytes: &[[u8; 4]]| bytes.get(at).copied().unwrap_or([0; 4]);
            let cavity = mesh.cavity.get(at).copied().unwrap_or(0);
            assert_eq!(there[..4], [mesh.mask[at], 0, cavity, 0], "vertex {at} of {key:?}");
            assert_eq!(there[4..8], or_none(&mesh.paint), "the paint of {at} of {key:?}");
            assert_eq!(there[8..], or_none(&mesh.finish), "the finish of {at} of {key:?}");
        }
    }
}

fn pool_by(device: &wgpu::Device, road: Road, parts: usize) -> MeshPool {
    let mut pool = MeshPool::with_capacities(device, VERTICES, INDICES);
    pool.staging = Staging::with(road, PART, parts);
    pool
}

/// Whatever is added, changed, emptied and forgotten, in one frame or in
/// several, with the pool growing and running out of room in between: what is
/// on the card is the newest mesh of each block that was not refused. By the
/// parts and by the browser's road.
#[test]
fn the_card_has_the_newest_mesh_of_every_block() {
    let Some(gpu) = device_or_skip("bytes of the pool") else {
        return;
    };
    let (device, queue) = (gpu.device(), gpu.queue());
    let config = ProptestConfig { cases: 64, ..ProptestConfig::default() };
    proptest!(config, |(steps in steps())| {
        for road in [Road::Parts, Road::Writes] {
            let mut pool = pool_by(device, road, 2);
            let mut expected = FxHashMap::default();
            for step in &steps {
                match *step {
                    Step::Put { key, vertices, triangles, seed, signals } => {
                        let mesh = mesh_of(vertices, triangles, seed, signals);
                        let refused = pool.stats().overflowed;
                        pool.upload(device, queue, key, &mesh);
                        if pool.stats().overflowed == refused {
                            expected.insert(key, mesh);
                        }
                    }
                    Step::Empty(key) => {
                        pool.upload(device, queue, key, &BrickMesh::default());
                        expected.remove(&key);
                    }
                    Step::HandOn(from, to) => {
                        pool.hand_on(from, to);
                        match expected.get(&from).cloned() {
                            Some(mesh) => drop(expected.insert(to, mesh)),
                            None => drop(expected.remove(&to)),
                        }
                    }
                    Step::Forget(body) => {
                        pool.forget_body(body);
                        expected.retain(|key, _| key.body != body);
                    }
                    Step::Reset => {
                        pool.reset();
                        expected.clear();
                    }
                    Step::Draw => pool.send_uploads(),
                }
            }
            holds(device, queue, &pool, &expected);

            // A block at a time, and not by a body or a reset, which start a
            // pair that is empty over.
            for key in expected.into_keys() {
                pool.upload(device, queue, key, &BrickMesh::default());
            }
            let left = pool.stats();
            let room = (left.vertices_reserved, left.indices_reserved);
            prop_assert_eq!((left.bricks, left.triangles, left.vertices, room), (0, 0, 0, (0, 0)));
        }
    });
}

/// A mesh handed on takes no room and is uploaded once; and either of the two
/// blocks may change or go, and the other is drawn as it was.
#[test]
fn a_mesh_handed_on_is_uploaded_once_and_each_block_keeps_its_own() {
    let Some(gpu) = device_or_skip("mesh handed on") else {
        return;
    };
    let (device, queue) = (gpu.device(), gpu.queue());
    let [row, folder] =
        [1, 2].map(|body| SlotKey { body: NodeId(body), coord: BrickCoord::new(0, 0, 0) });
    let (mesh, other) = (mesh_of(200, 100, 1, true), mesh_of(200, 100, 2, true));
    for (first, second) in [(row, folder), (folder, row)] {
        let mut pool = pool_by(device, Road::Parts, 2);
        pool.upload(device, queue, row, &mesh);
        let alone = pool.stats();
        for _ in 0..2 {
            pool.hand_on(row, folder);
            let both = pool.stats();
            assert_eq!((both.bricks, both.triangles), (2, alone.triangles));
            assert_eq!(both.vertices_reserved, alone.vertices_reserved);
        }
        holds(
            device,
            queue,
            &pool,
            &FxHashMap::from_iter([(row, mesh.clone()), (folder, mesh.clone())]),
        );

        // As small as the one there, which it would be written over.
        pool.upload(device, queue, first, &other);
        holds(
            device,
            queue,
            &pool,
            &FxHashMap::from_iter([(first, other.clone()), (second, mesh.clone())]),
        );
        pool.forget_body(first.body);
        holds(device, queue, &pool, &FxHashMap::from_iter([(second, mesh.clone())]));
        assert_eq!(pool.stats().vertices_reserved, alone.vertices_reserved);
    }
}

/// A block larger than a part goes by itself, after what was put before it
/// and before what is put after it. Here all three are one block, and take
/// the same room.
#[test]
fn a_block_too_large_for_a_part_keeps_its_turn() {
    let Some(gpu) = device_or_skip("large block of the pool") else {
        return;
    };
    let (device, queue) = (gpu.device(), gpu.queue());
    let key = SlotKey { body: NodeId(1), coord: BrickCoord::new(0, 0, 0) };
    let large = mesh_of(1100, 1500, 1, true);
    const { assert!(1100 * 36 + 1500 * 12 > PART) };
    let mut pool = pool_by(device, Road::Parts, 2);
    pool.upload(device, queue, key, &large);
    for small_last in [false, true] {
        pool.upload(device, queue, key, &mesh_of(200, 100, 2, true));
        let mut last = mesh_of(1100, 1500, 3, true);
        pool.upload(device, queue, key, &last);
        if small_last {
            last = mesh_of(300, 200, 4, true);
            pool.upload(device, queue, key, &last);
        }
        holds(device, queue, &pool, &FxHashMap::from_iter([(key, last)]));
    }
}

/// A card that is slow to answer, as one is that has slept, is not waited for:
/// a body is handed over while the only part is still with the card, and is
/// there in the end.
///
/// What makes the card slow goes in that part's own submission. One before it
/// would not do: lavapipe holds a second `submit` until the first is done.
#[test]
fn an_upload_does_not_wait_for_the_card() {
    let Some(gpu) = device_or_skip("upload to a busy card") else {
        return;
    };
    let (device, queue) = (gpu.device(), gpu.queue());
    let mut pool = pool_by(device, Road::Parts, 1);
    let mut blocks = (0..12).map(|x| {
        let key = SlotKey { body: NodeId(1), coord: BrickCoord::new(x, 0, 0) };
        (key, mesh_of(700, 900, x as u32, true))
    });
    let mut expected = FxHashMap::default();

    let (key, first) = blocks.next().expect("a first block");
    pool.upload(device, queue, key, &first);
    expected.insert(key, first);
    // About a second of work for a software adapter.
    let size = 64 << 20;
    let [from, into] = [wgpu::BufferUsages::COPY_SRC, wgpu::BufferUsages::COPY_DST].map(|usage| {
        let label = Some("something to copy");
        device.create_buffer(&wgpu::BufferDescriptor {
            label,
            size,
            usage,
            mapped_at_creation: false,
        })
    });
    let copies = pool.staging.copies().expect("the first block is in the part");
    for _ in 0..100 {
        copies.copy_buffer_to_buffer(&from, 0, &into, 0, size);
    }
    pool.send_uploads();
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let says = done.clone();
    queue.on_submitted_work_done(move || says.store(true, Ordering::Relaxed));

    for (key, mesh) in blocks {
        pool.upload(device, queue, key, &mesh);
        expected.insert(key, mesh);
    }
    let _ = device.poll(wgpu::PollType::Poll);
    assert!(!done.load(Ordering::Relaxed), "the upload waited for the card");
    holds(device, queue, &pool, &expected);
}

/// However much is uploaded in one frame, the staging kept is the parts.
#[test]
fn a_whole_body_goes_through_the_parts_there_are() {
    let Some(gpu) = device_or_skip("parts of the pool") else {
        return;
    };
    let (device, queue) = (gpu.device(), gpu.queue());
    let mut pool = pool_by(device, Road::Parts, 1);
    let mut expected = FxHashMap::default();
    for turn in 0..10 {
        for x in 0..12 {
            let key = SlotKey { body: NodeId(1), coord: BrickCoord::new(x, 0, 0) };
            let mesh = mesh_of(700, 900, (turn * 100 + x) as u32, true);
            pool.upload(device, queue, key, &mesh);
            expected.insert(key, mesh);
        }
    }
    assert_eq!(pool.stats().overflowed, 0);
    assert_eq!(pool.staging.parts_made(), 1);
    holds(device, queue, &pool, &expected);
}
