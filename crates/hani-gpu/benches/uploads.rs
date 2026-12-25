// SPDX-License-Identifier: AGPL-3.0-only

//! Where the time goes when a frame's meshes are put in the renderer's
//! buffers, and what other ways of doing it would take (issue 723). Not a
//! gate and nothing the application runs: a probe, to be run by hand on a
//! machine with a graphics card.
//!
//! The blocks are those a stroke of Draw dirties on the 30 mm ball at a
//! 0.0625 mm voxel, by the time there are enough of them, and then every
//! block of the ball. The renderer's own door, `SculptRenderer::upload_brick`,
//! is timed first. The rest write the same bytes to the same places of a set
//! of buffers of the probe's own, laid out as the pool lays them out: by a
//! `write_buffer` a run, which was the pool's way until that issue, and by
//! staging of several kinds. `docs/PERFORMANCE.md` has what they came to.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use glam::Vec3;
use hani_core::{
    BrickCoord, BrickMesh, Brush, BrushDirection, BrushKind, BrushScratch, Stamp, Volume,
};
use hani_gpu::{SculptRenderer, SlotKey, THE_ONLY_BODY};
use rayon::prelude::*;
use wgpu::BufferUsages as Usage;
use wgpu::util::StagingBelt;

const VOXEL_SIZE: f32 = 0.0625;
const MODEL_RADIUS: f32 = 30.0;
const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8UnormSrgb;
/// The batches: the radius of the Draw, the blocks it is to dirty, and where
/// on the ball. The largest brush there is at this voxel is 6.25 mm.
const BATCHES: [(f32, usize, f32); 3] = [(3.0, 64, 0.0), (6.25, 276, 0.6), (6.25, 669, -0.6)];
/// Times each thing is done; the middle one is quoted.
const RUNS: usize = 21;
/// The same for the whole ball.
const WHOLE_RUNS: usize = 7;
/// Runs after the card was left alone for [`SLEEP`], which is as long as a
/// ring cut computes: a card in a laptop slows its clocks in it.
const RUNS_FROM_SLEEP: usize = 5;
const SLEEP: Duration = Duration::from_secs(3);
/// What the pool hands room out in, vertices or indices.
const GRANULARITY: u64 = 256;
const MB: u64 = 1024 * 1024;

fn millis_since(began: Instant) -> f64 {
    began.elapsed().as_secs_f64() * 1000.0
}

/// The middle of some timings, and their spread.
#[derive(Default)]
struct Timings(Vec<f64>);

impl Timings {
    fn shown(&self) -> String {
        let mut sorted = self.0.clone();
        sorted.sort_by(f64::total_cmp);
        let at = |part: usize| sorted[(sorted.len() - 1) * part / 10];
        format!("{:7.2} ({:.2} to {:.2})", at(5), at(1), at(9))
    }
}

/// The blocks a stroke of Draw dirties by the time there are `wanted` of
/// them, along a line of its own on the ball.
fn blocks_of_a_stroke(
    volume: &mut Volume,
    radius: f32,
    wanted: usize,
    height: f32,
) -> Vec<BrickCoord> {
    let brush = Brush { kind: BrushKind::Draw, radius, strength: 0.25, ..Brush::default() };
    let mut scratch = BrushScratch::new();
    let mut stamps = 0;
    while volume.dirty_count() < wanted {
        let angle = stamps as f32 * 0.25 * radius / MODEL_RADIUS;
        let normal = Vec3::new(angle.cos(), height, angle.sin()).normalize();
        let stamp = Stamp::new(normal * MODEL_RADIUS, normal, BrushDirection::Add);
        brush.apply(volume, &stamp, &mut scratch);
        stamps += 1;
    }
    let mut dirty = Vec::new();
    volume.take_dirty(&mut dirty);
    dirty
}

/// The three buffers of one pair of the pool.
struct Pair([wgpu::Buffer; 3]);

/// One run of bytes: which of the three buffers, where in it, how many.
#[derive(Clone, Copy)]
struct Run {
    buffer: usize,
    at: u64,
    bytes: u64,
}

/// A mesh with the pair it goes in and its three runs there.
struct Placed<'a> {
    mesh: &'a BrickMesh,
    pair: usize,
    base: u32,
    runs: [Run; 3],
}

impl Placed<'_> {
    fn bytes(&self) -> u64 {
        self.runs.iter().map(|run| run.bytes).sum()
    }

    /// What goes to the three buffers, one after the other, into `into`.
    fn put(&self, into: &mut [u8]) {
        let (vertices, rest) = into.split_at_mut(self.runs[0].bytes as usize);
        let (indices, attributes) = rest.split_at_mut(self.runs[1].bytes as usize);
        vertices.copy_from_slice(bytemuck::cast_slice(&self.mesh.vertices));
        for (four, index) in indices.as_chunks_mut::<4>().0.iter_mut().zip(&self.mesh.indices) {
            *four = (index + self.base).to_le_bytes();
        }
        for (at, twelve) in attributes.as_chunks_mut::<12>().0.iter_mut().enumerate() {
            let [r, g, b, a] = self.mesh.paint.get(at).copied().unwrap_or_default();
            let [metal, flake, coat, rough] = self.mesh.finish.get(at).copied().unwrap_or_default();
            let cavity = self.mesh.cavity.get(at).copied().unwrap_or_default();
            *twelve = [self.mesh.mask[at], 0, cavity, 0, r, g, b, a, metal, flake, coat, rough];
        }
    }
}

/// The meshes with a surface, each in room of its own as the pool gives it.
fn placed(meshes: &[BrickMesh], vertices_a_pair: u64, indices_a_pair: u64) -> Vec<Placed<'_>> {
    let (mut pair, mut vertices, mut indices) = (0, 0, 0);
    let mut all = Vec::new();
    for mesh in meshes.iter().filter(|mesh| !mesh.is_empty()) {
        let need = |count: usize| (count as u64).next_multiple_of(GRANULARITY);
        let (more_vertices, more_indices) = (need(mesh.vertices.len()), need(mesh.indices.len()));
        if vertices + more_vertices > vertices_a_pair || indices + more_indices > indices_a_pair {
            (pair, vertices, indices) = (pair + 1, 0, 0);
        }
        let count = mesh.vertices.len() as u64;
        all.push(Placed {
            mesh,
            pair,
            base: vertices as u32,
            runs: [
                Run { buffer: 0, at: vertices * 24, bytes: count * 24 },
                Run { buffer: 1, at: indices * 4, bytes: mesh.indices.len() as u64 * 4 },
                Run { buffer: 2, at: vertices * 12, bytes: count * 12 },
            ],
        });
        vertices += more_vertices;
        indices += more_indices;
    }
    all
}

struct Card {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

impl Card {
    fn wait(&self) {
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("the device answers");
    }

    fn pairs(&self, count: usize, vertices: u64, indices: u64) -> Vec<Pair> {
        let of = |size: u64, usage: Usage| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("uploads probe"),
                size,
                usage: usage | Usage::COPY_DST,
                mapped_at_creation: false,
            })
        };
        (0..count)
            .map(|_| {
                Pair([
                    of(vertices * 24, Usage::VERTEX),
                    of(indices * 4, Usage::INDEX),
                    of(vertices * 12, Usage::VERTEX),
                ])
            })
            .collect()
    }

    fn staging(&self, size: u64) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("uploads probe, staging"),
            size,
            usage: Usage::MAP_WRITE | Usage::COPY_SRC,
            mapped_at_creation: true,
        })
    }

    fn encoder(&self) -> wgpu::CommandEncoder {
        self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default())
    }

    /// One part of a frame: `placed` put in a mapped `staging` one after the
    /// other, on this thread or across the cores, and copied from there to
    /// where they go in one submission.
    fn sends(&self, pairs: &[Pair], placed: &[Placed<'_>], staging: &wgpu::Buffer, cores: bool) {
        let bytes: u64 = placed.iter().map(Placed::bytes).sum();
        if bytes == 0 {
            return;
        }
        {
            let mut mapped = staging.slice(..bytes).get_mapped_range_mut();
            let mut rest: &mut [u8] = &mut mapped;
            let mut fills = Vec::with_capacity(placed.len());
            for block in placed {
                let (into, after) = rest.split_at_mut(block.bytes() as usize);
                fills.push((block, into));
                rest = after;
            }
            if cores {
                fills.into_par_iter().for_each(|(block, into)| block.put(into));
            } else {
                fills.into_iter().for_each(|(block, into)| block.put(into));
            }
        }
        staging.unmap();
        let mut encoder = self.encoder();
        let mut from = 0;
        for block in placed {
            for run in block.runs {
                let into = &pairs[block.pair].0[run.buffer];
                encoder.copy_buffer_to_buffer(staging, from, into, run.at, run.bytes);
                from += run.bytes;
            }
        }
        self.queue.submit([encoder.finish()]);
    }

    /// `all` in parts of at most `part` bytes.
    fn parts<'a, 'b>(&self, all: &'a [Placed<'b>], part: u64) -> Vec<&'a [Placed<'b>]> {
        let (mut parts, mut began, mut filled) = (Vec::new(), 0, 0);
        for (at, block) in all.iter().enumerate() {
            if filled + block.bytes() > part {
                parts.push(&all[began..at]);
                (began, filled) = (at, 0);
            }
            filled += block.bytes();
        }
        parts.push(&all[began..]);
        parts
    }

    /// Times `does` on this thread, and until the card is done with it.
    /// `between` readies the next run outside the clocks.
    fn timed(&self, runs: usize, what: &str, mut does: impl FnMut(), mut between: impl FnMut()) {
        let (mut thread, mut done) = (Timings::default(), Timings::default());
        for run in 0..=runs {
            let began = Instant::now();
            does();
            let on_the_thread = millis_since(began);
            self.wait();
            // The first allocates what the rest find there.
            if run > 0 {
                thread.0.push(on_the_thread);
                done.0.push(millis_since(began));
            }
            between();
            self.wait();
        }
        println!("  {what:<44} {:<26} {}", thread.shown(), done.shown());
    }
}

/// Every way of putting `meshes` on the card.
fn ways(card: &Card, blocks: &[BrickCoord], meshes: &[BrickMesh], whole: bool) {
    let runs = if whole { WHOLE_RUNS } else { RUNS };
    // As the pool's pairs: 264 MB of vertices and of indices.
    let (vertices, indices) = (11_000_000, 66_000_000);
    let all = placed(meshes, vertices, indices);
    let pairs = card.pairs(all.last().map_or(1, |last| last.pair + 1), vertices, indices);
    let bytes: u64 = all.iter().map(Placed::bytes).sum();
    println!(
        "\n{} blocks, {} with a surface, {:.1} MB in {} pairs\n  {:<44} {:<26} until done",
        blocks.len(),
        all.len(),
        bytes as f64 / 1.0e6,
        pairs.len(),
        "",
        "on the thread"
    );
    let queue = &card.queue;

    if whole {
        // With the pool to make, which `between` throws away.
        let new = || SculptRenderer::new(&card.device, queue, TARGET_FORMAT);
        let renderer = RefCell::new(new());
        let into_a_new_one = || {
            uploaded(card, &mut renderer.borrow_mut(), blocks, meshes);
            renderer.borrow().send_uploads();
            queue.submit([]);
        };
        card.timed(3, "upload_brick, a pool that has to grow", into_a_new_one, || {
            *renderer.borrow_mut() = new();
        });
    }
    let mut renderer = SculptRenderer::new(&card.device, queue, TARGET_FORMAT);
    let mut the_pool = || {
        uploaded(card, &mut renderer, blocks, meshes);
        renderer.send_uploads();
        queue.submit([]);
    };
    card.timed(runs, "upload_brick", &mut the_pool, || {});
    if whole {
        card.timed(RUNS_FROM_SLEEP, "upload_brick, the card asleep", the_pool, || {
            card.wait();
            std::thread::sleep(SLEEP);
        });
    }

    // A `write_buffer` a run, in its parts.
    let mut packed: Vec<Vec<u8>> = all.iter().map(|b| vec![0; b.bytes() as usize]).collect();
    let packs = |packed: &mut Vec<Vec<u8>>| {
        for (block, into) in all.iter().zip(packed) {
            block.put(into);
        }
    };
    card.timed(runs, "packing the bytes", || packs(&mut packed), || {});
    let writes = || {
        for (block, from) in all.iter().zip(&packed) {
            let mut rest = from.as_slice();
            for run in block.runs {
                let (these, after) = rest.split_at(run.bytes as usize);
                queue.write_buffer(&pairs[block.pair].0[run.buffer], run.at, these);
                rest = after;
            }
        }
    };
    let writes_and_submits = || {
        writes();
        queue.submit([]);
    };
    card.timed(runs, "a write_buffer a run, and the submit", writes_and_submits, || {});
    card.timed(runs, "  the writes alone", writes, || {
        queue.submit([]);
    });
    let writes_nothing = || {
        for block in &all {
            for run in block.runs {
                let size = wgpu::BufferSize::new(run.bytes).expect("a surface has bytes");
                let into = &pairs[block.pair].0[run.buffer];
                drop(queue.write_buffer_with(into, run.at, size));
            }
        }
    };
    card.timed(runs, "  the writes with no byte copied", writes_nothing, || {
        queue.submit([]);
    });

    // One staging buffer.
    let most = all.iter().map(Placed::bytes).max().unwrap_or(0);
    if !whole {
        for cores in [false, true] {
            let how = if cores { "the cores" } else { "one thread" };
            let new = || card.sends(&pairs, &all, &card.staging(bytes), cores);
            card.timed(runs, &format!("a new staging buffer, {how}"), new, || {});
            let kept = card.staging(bytes);
            let again = || kept.map_async(wgpu::MapMode::Write, .., |done| done.expect("it maps"));
            let sends = || card.sends(&pairs, &all, &kept, cores);
            card.timed(runs, &format!("a kept staging buffer, {how}"), sends, again);
        }
    }
    for part in [1, 2, 4, 8, 16, 32, 64] {
        let part = (part * MB).max(most);
        if part / 2 > bytes {
            break;
        }
        let parts = card.parts(&all, part);
        let megabytes = part / MB;
        let belt = RefCell::new(StagingBelt::new(part));
        let by_belt = || {
            let mut belt = belt.borrow_mut();
            for blocks in &parts {
                let mut encoder = card.encoder();
                for block in *blocks {
                    let slice = belt.allocate(
                        wgpu::BufferSize::new(block.bytes()).expect("a surface has bytes"),
                        wgpu::BufferSize::new(8).expect("eight"),
                        &card.device,
                    );
                    block.put(&mut slice.get_mapped_range_mut());
                    let mut from = slice.offset();
                    for run in block.runs {
                        let into = &pairs[block.pair].0[run.buffer];
                        encoder.copy_buffer_to_buffer(
                            slice.buffer(),
                            from,
                            into,
                            run.at,
                            run.bytes,
                        );
                        from += run.bytes;
                    }
                }
                belt.finish();
                queue.submit([encoder.finish()]);
                belt.recall();
            }
        };
        card.timed(runs, &format!("the belt, chunks of {megabytes} MB"), by_belt, || {});
        if whole {
            for cores in [false, true] {
                let how = if cores { "the cores" } else { "one thread" };
                let new = || {
                    for blocks in &parts {
                        card.sends(&pairs, blocks, &card.staging(part), cores);
                    }
                };
                let what = format!("new staging of {megabytes} MB, {how}");
                card.timed(runs, &what, new, || {});
            }
        }
    }
}

fn uploaded(
    card: &Card,
    renderer: &mut SculptRenderer,
    blocks: &[BrickCoord],
    meshes: &[BrickMesh],
) {
    for (&coord, mesh) in blocks.iter().zip(meshes) {
        let key = SlotKey { body: THE_ONLY_BODY, coord };
        renderer.upload_brick(&card.device, &card.queue, key, mesh);
    }
}

fn main() {
    #[expect(
        clippy::disallowed_methods,
        clippy::disallowed_types,
        reason = "a bench is a process of its own with one thread, and asks for the fast adapter"
    )]
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    })) else {
        eprintln!("no usable wgpu adapter, skipping the uploads probe");
        return;
    };
    let Ok((device, queue)) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
    else {
        eprintln!("could not open a device, skipping the uploads probe");
        return;
    };
    let info = adapter.get_info();
    println!(
        "uploads probe on {} ({:?}, {} {}), {} threads, the middle of {RUNS} runs in ms \
         ({WHOLE_RUNS} for the whole ball), and a tenth from each end",
        info.name,
        info.backend,
        info.driver,
        info.driver_info,
        rayon::current_num_threads()
    );

    let card = Card { device, queue };
    let mut volume = Volume::new(VOXEL_SIZE);
    volume.seed_sphere(Vec3::ZERO, MODEL_RADIUS);
    let mut every = Vec::new();
    volume.take_dirty(&mut every);
    for (radius, wanted, height) in BATCHES {
        let blocks = blocks_of_a_stroke(&mut volume, radius, wanted, height);
        let mut meshes = vec![BrickMesh::default(); blocks.len()];
        volume.mesh_bricks(&blocks, &mut meshes);
        ways(&card, &blocks, &meshes, false);
    }
    volume.mark_everything_dirty();
    every.clear();
    volume.take_dirty(&mut every);
    let mut meshes = vec![BrickMesh::default(); every.len()];
    volume.mesh_bricks(&every, &mut meshes);
    ways(&card, &every, &meshes, true);
}
