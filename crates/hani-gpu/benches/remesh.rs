// SPDX-License-Identifier: AGPL-3.0-only

//! What meshing on the graphics card would take, beside what it takes on the
//! processor (issue 59, slice A). Not a gate and nothing the application
//! runs: a probe, to be run by hand on a machine with a card.
//!
//! The blocks are those a stroke of Draw dirties on the 30 mm ball at a
//! 0.0625 mm voxel, by the time there are enough of them. Then, for the same
//! blocks:
//!
//! - the processor: `Volume::mesh_bricks` across its cores, and the meshes
//!   put in the renderer's buffers by `SculptRenderer::upload_brick`;
//! - the card: their aprons copied to it, surface nets over them in two
//!   compute passes (`remesh.wgsl`), and the counts read back.
//!
//! The mesh the card made is read back too, outside every clock, and held to
//! the processor's, so that what is timed is known to do the work.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

use glam::Vec3;
use hani_core::{
    APRON_VOXELS, ApronBuffer, BRICK_VOXELS, BrickCoord, BrickMesh, Brush, BrushDirection,
    BrushKind, BrushScratch, Stamp, Volume,
};
use hani_gpu::{SculptRenderer, SlotKey, THE_ONLY_BODY};
use rayon::prelude::*;

const VOXEL_SIZE: f32 = 0.0625;
const MODEL_RADIUS: f32 = 30.0;
const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8UnormSrgb;
/// The batches: the radius of the Draw, the blocks it is to dirty, and where
/// on the ball. The largest brush there is at this voxel is 6.25 mm.
const BATCHES: [(f32, usize, f32); 3] = [(3.0, 64, 0.0), (6.25, 276, 0.6), (6.25, 669, -0.6)];
/// Times each thing is done; the middle one is quoted.
const RUNS: usize = 21;
/// Cells of an apron along one axis, and in all.
const CELLS: u32 = 33;
const ALL_CELLS: u64 = 33 * 33 * 33;
/// `Counted` of the shader, in words.
const COUNTED: usize = 6;

fn millis_since(began: Instant) -> f64 {
    began.elapsed().as_secs_f64() * 1000.0
}

/// The middle of some timings, and their spread.
struct Timings(Vec<f64>);

impl Timings {
    fn new() -> Self {
        Timings(Vec::with_capacity(RUNS))
    }

    fn middle(&self) -> f64 {
        let mut sorted = self.0.clone();
        sorted.sort_by(f64::total_cmp);
        sorted[sorted.len() / 2]
    }

    fn shown(&self) -> String {
        let mut sorted = self.0.clone();
        sorted.sort_by(f64::total_cmp);
        let at = |part: usize| sorted[(sorted.len() - 1) * part / 10];
        format!("{:7.2} ({:.2} to {:.2})", self.middle(), at(1), at(9))
    }
}

/// How the samples go over.
#[derive(Clone, Copy, PartialEq)]
enum Samples {
    /// As they are in the field.
    Floats,
    /// Two to a word, 16 bits each over the band's six voxels.
    Shorts,
}

impl Samples {
    fn bytes(self) -> usize {
        match self {
            Samples::Floats => APRON_VOXELS * 4,
            Samples::Shorts => APRON_VOXELS * 2,
        }
    }

    fn put(self, apron: &ApronBuffer, into: &mut [u8]) {
        match self {
            Samples::Floats => into.copy_from_slice(bytemuck::cast_slice(apron.samples())),
            Samples::Shorts => {
                for (two, sample) in into.as_chunks_mut::<2>().0.iter_mut().zip(apron.samples()) {
                    let near = (sample / 3.0).clamp(-1.0, 1.0) * 32767.0;
                    // Which side of the surface a sample is on is kept.
                    let short = if *sample < 0.0 { (near as i16).min(-1) } else { near as i16 };
                    *two = short.to_le_bytes();
                }
            }
        }
    }
}

/// The blocks a stroke of Draw dirties by the time there are `wanted` of
/// them, along a line of its own on the ball, and the stamps it took.
fn blocks_of_a_stroke(
    volume: &mut Volume,
    radius: f32,
    wanted: usize,
    height: f32,
) -> (usize, Vec<BrickCoord>) {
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
    (stamps, dirty)
}

struct Card {
    device: wgpu::Device,
    queue: wgpu::Queue,
    find: wgpu::ComputePipeline,
    make: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
}

impl Card {
    fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        let module = device.create_shader_module(wgpu::include_wgsl!("remesh.wgsl"));
        let entry = |binding: u32, ty: wgpu::BufferBindingType| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let read = wgpu::BufferBindingType::Storage { read_only: true };
        let write = wgpu::BufferBindingType::Storage { read_only: false };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("remesh probe"),
            entries: &[
                entry(0, wgpu::BufferBindingType::Uniform),
                entry(1, read),
                entry(2, read),
                entry(3, write),
                entry(4, write),
                entry(5, write),
                entry(6, write),
                entry(7, write),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("remesh probe"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = |entry_point: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry_point),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry_point),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        let (find, make) = (pipeline("find_vertices"), pipeline("make_quads"));
        Card { device, queue, find, make, layout }
    }

    fn buffer(&self, label: &str, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage,
            mapped_at_creation: false,
        })
    }

    fn wait(&self) {
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("the device answers");
    }

    fn map(&self, buffer: &wgpu::Buffer, mode: wgpu::MapMode) {
        buffer.map_async(mode, .., |mapped| mapped.expect("the buffer maps"));
        self.wait();
    }

    /// All of a buffer the card wrote, outside every clock.
    fn read(&self, buffer: &wgpu::Buffer) -> Vec<u32> {
        let usage = wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST;
        let here = self.buffer("read", buffer.size(), usage);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(buffer, 0, &here, 0, buffer.size());
        self.queue.submit([encoder.finish()]);
        self.map(&here, wgpu::MapMode::Read);
        let words = bytemuck::cast_slice(&here.slice(..).get_mapped_range()).to_vec();
        here.unmap();
        words
    }
}

/// The processor's way: the meshing, the writes and their submission on the
/// thread, and from the first write until the card has it all.
struct Processor {
    meshing: Timings,
    upload: Timings,
    upload_done: Timings,
}

fn the_processor(
    volume: &Volume,
    blocks: &[BrickCoord],
    card: &Card,
    renderer: &mut SculptRenderer,
) -> (Processor, Vec<BrickMesh>) {
    let mut meshes = vec![BrickMesh::default(); blocks.len()];
    let mut took =
        Processor { meshing: Timings::new(), upload: Timings::new(), upload_done: Timings::new() };
    for run in 0..=RUNS {
        let began = Instant::now();
        volume.mesh_bricks(blocks, &mut meshes);
        let meshing = millis_since(began);
        let began = Instant::now();
        for (&coord, mesh) in blocks.iter().zip(&meshes) {
            let key = SlotKey { body: THE_ONLY_BODY, coord };
            renderer.upload_brick(&card.device, &card.queue, key, mesh);
        }
        card.queue.submit([]);
        let upload = millis_since(began);
        card.wait();
        // The first allocates what the rest find there.
        if run > 0 {
            took.meshing.0.push(meshing);
            took.upload.0.push(upload);
            took.upload_done.0.push(millis_since(began));
        }
    }
    (took, meshes)
}

fn the_card(
    volume: &Volume,
    blocks: &[BrickCoord],
    meshes: &[BrickMesh],
    card: &Card,
    samples: Samples,
) {
    use wgpu::BufferUsages as Usage;
    let count = blocks.len();
    let bytes = count * samples.bytes();
    // Room for the fullest block of these, which a renderer would not know
    // beforehand: the probe is to flatter the card where it is in doubt.
    let most = |of: fn(&BrickMesh) -> usize| meshes.iter().map(of).max().unwrap_or(0) as u32;
    let room = most(|mesh| mesh.vertices.len()).next_multiple_of(64).max(64) + 64;
    let index_room = most(|mesh| mesh.indices.len()).max(6) + 60;

    let storage = Usage::STORAGE | Usage::COPY_DST | Usage::COPY_SRC;
    let of = |label: &str, size: u64| card.buffer(label, size, storage);
    let probe = card.buffer("probe", 16, Usage::UNIFORM | Usage::COPY_DST);
    let on_card = of("samples", bytes as u64);
    let origins = of("origins", count as u64 * 16);
    let counted = of("counted", (count * COUNTED * 4) as u64);
    let vertices = of("vertices", count as u64 * u64::from(room) * 24);
    let cells = of("cells", count as u64 * u64::from(room) * 4);
    let vertex_of = of("vertex of", count as u64 * ALL_CELLS * 4);
    let indices = of("indices", count as u64 * u64::from(index_room) * 4);
    let staging = card.buffer("staging", bytes as u64, Usage::MAP_WRITE | Usage::COPY_SRC);
    // The voxels of the blocks without their halo, which is what an edit made
    // on the card would have to bring back to be undone or saved.
    let field = (count * BRICK_VOXELS * samples.bytes() / APRON_VOXELS) as u64;
    let field_here = card.buffer("field", field, Usage::MAP_READ | Usage::COPY_DST);
    let counts_here = card.buffer("counts", counted.size(), Usage::MAP_READ | Usage::COPY_DST);

    let shorts = u32::from(samples == Samples::Shorts);
    let settings = [VOXEL_SIZE.to_bits(), room, shorts, index_room];
    card.queue.write_buffer(&probe, 0, bytemuck::cast_slice(&settings));
    let at: Vec<[i32; 4]> =
        blocks.iter().map(|coord| coord.apron_origin().extend(0).to_array()).collect();
    card.queue.write_buffer(&origins, 0, bytemuck::cast_slice(&at));
    let zeros = vec![0u32; count * COUNTED];

    let bound = [&probe, &on_card, &origins, &counted, &vertices, &cells, &vertex_of, &indices];
    let entries: Vec<wgpu::BindGroupEntry<'_>> = (0..)
        .zip(bound)
        .map(|(binding, buffer)| wgpu::BindGroupEntry {
            binding,
            resource: buffer.as_entire_binding(),
        })
        .collect();
    let group = card.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("remesh probe"),
        layout: &card.layout,
        entries: &entries,
    });

    // Six moments of the card's own clock: round the copy, and round each
    // pass.
    let marks = card.device.create_query_set(&wgpu::QuerySetDescriptor {
        label: Some("remesh probe"),
        ty: wgpu::QueryType::Timestamp,
        count: 6,
    });
    let marks_on_card = card.buffer("marks", 48, Usage::QUERY_RESOLVE | Usage::COPY_SRC);
    let marks_here = card.buffer("marks here", 48, Usage::MAP_READ | Usage::COPY_DST);
    let tick = f64::from(card.queue.get_timestamp_period()) / 1.0e6;

    let encode_passes = |encoder: &mut wgpu::CommandEncoder| {
        for (pipeline, first, (x, y, z)) in [
            (&card.find, 2, (count as u32, CELLS.div_ceil(7), CELLS)),
            (&card.make, 4, (count as u32, room.div_ceil(64), 1)),
        ] {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("remesh probe"),
                timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
                    query_set: &marks,
                    beginning_of_pass_write_index: Some(first),
                    end_of_pass_write_index: Some(first + 1),
                }),
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(x, y, z);
        }
    };
    let fill_the_staging = |aprons: &[ApronBuffer]| {
        let mut mapped = staging.slice(..).get_mapped_range_mut();
        mapped
            .par_chunks_exact_mut(samples.bytes())
            .zip(aprons)
            .for_each(|(into, apron)| samples.put(apron, into));
        drop(mapped);
        staging.unmap();
    };

    let mut aprons: Vec<ApronBuffer> = (0..count).map(|_| ApronBuffer::new()).collect();
    let mut packed = vec![0u8; bytes];
    let mut gather = Timings::new();
    let mut by_write = Timings::new();
    let mut by_write_done = Timings::new();
    let mut by_staging = Timings::new();
    let mut by_staging_done = Timings::new();
    let mut pass = Timings::new();
    let mut read_back = Timings::new();
    let mut field_back = Timings::new();
    let mut together = Timings::new();
    let mut whole_thread = Timings::new();
    let mut whole = Timings::new();
    let mut copying_on_card = Timings::new();
    let mut finding_on_card = Timings::new();
    let mut making_on_card = Timings::new();

    card.map(&staging, wgpu::MapMode::Write);
    for run in 0..=RUNS {
        let mut took = [0.0f64; 11];
        let began = Instant::now();
        blocks
            .par_iter()
            .zip(&mut aprons)
            .for_each(|(&coord, apron)| volume.gather_apron(coord, apron));
        took[0] = millis_since(began);

        // The upload by the queue's own door, as the renderer's is.
        for (into, apron) in packed.chunks_exact_mut(samples.bytes()).zip(&aprons) {
            samples.put(apron, into);
        }
        let began = Instant::now();
        card.queue.write_buffer(&on_card, 0, &packed);
        card.queue.submit([]);
        took[1] = millis_since(began);
        card.wait();
        took[2] = millis_since(began);

        // By a buffer kept mapped, filled across the cores.
        let began = Instant::now();
        fill_the_staging(&aprons);
        let mut encoder = card.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&staging, 0, &on_card, 0, bytes as u64);
        card.queue.submit([encoder.finish()]);
        took[3] = millis_since(began);
        card.wait();
        took[4] = millis_since(began);
        card.map(&staging, wgpu::MapMode::Write);

        // The passes alone, the samples being there.
        card.queue.write_buffer(&counted, 0, bytemuck::cast_slice(&zeros));
        card.queue.submit([]);
        card.wait();
        let began = Instant::now();
        let mut encoder = card.device.create_command_encoder(&Default::default());
        encode_passes(&mut encoder);
        card.queue.submit([encoder.finish()]);
        card.wait();
        took[5] = millis_since(began);

        // The counts alone.
        let began = Instant::now();
        let mut encoder = card.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&counted, 0, &counts_here, 0, counted.size());
        card.queue.submit([encoder.finish()]);
        card.map(&counts_here, wgpu::MapMode::Read);
        took[6] = millis_since(began);
        counts_here.unmap();

        // The field alone, copied out of the mapped buffer across the cores.
        let began = Instant::now();
        let mut encoder = card.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&on_card, 0, &field_here, 0, field);
        card.queue.submit([encoder.finish()]);
        card.map(&field_here, wgpu::MapMode::Read);
        let brick = field as usize / count;
        packed
            .par_chunks_mut(brick)
            .zip(field_here.slice(..).get_mapped_range().par_chunks(brick))
            .for_each(|(into, from)| into[..from.len()].copy_from_slice(from));
        took[8] = millis_since(began);
        field_here.unmap();

        // The upload, the passes and the counts in one submission: what the
        // rule of the brief is about.
        card.queue.write_buffer(&counted, 0, bytemuck::cast_slice(&zeros));
        card.queue.submit([]);
        card.wait();
        let began = Instant::now();
        fill_the_staging(&aprons);
        let mut encoder = card.device.create_command_encoder(&Default::default());
        encoder.write_timestamp(&marks, 0);
        encoder.copy_buffer_to_buffer(&staging, 0, &on_card, 0, bytes as u64);
        encoder.write_timestamp(&marks, 1);
        encode_passes(&mut encoder);
        encoder.copy_buffer_to_buffer(&counted, 0, &counts_here, 0, counted.size());
        encoder.resolve_query_set(&marks, 0..6, &marks_on_card, 0);
        encoder.copy_buffer_to_buffer(&marks_on_card, 0, &marks_here, 0, 48);
        card.queue.submit([encoder.finish()]);
        card.map(&counts_here, wgpu::MapMode::Read);
        took[7] = millis_since(began);
        counts_here.unmap();
        card.map(&staging, wgpu::MapMode::Write);
        card.map(&marks_here, wgpu::MapMode::Read);
        let marked: Vec<u64> =
            bytemuck::cast_slice(&marks_here.slice(..).get_mapped_range()).to_vec();
        marks_here.unmap();

        // All of slice A at its best: each apron gathered and packed into the
        // mapped buffer while it is in the core's cache, then as above.
        card.queue.write_buffer(&counted, 0, bytemuck::cast_slice(&zeros));
        card.queue.submit([]);
        card.wait();
        let began = Instant::now();
        let mut mapped = staging.slice(..).get_mapped_range_mut();
        mapped.par_chunks_exact_mut(samples.bytes()).zip(blocks).for_each(|(into, &coord)| {
            // One a thread, as the processor's meshing keeps its own.
            thread_local!(static KEPT: RefCell<ApronBuffer> = RefCell::new(ApronBuffer::new()));
            KEPT.with_borrow_mut(|apron| {
                volume.gather_apron(coord, apron);
                samples.put(apron, into);
            });
        });
        drop(mapped);
        staging.unmap();
        let mut encoder = card.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&staging, 0, &on_card, 0, bytes as u64);
        encode_passes(&mut encoder);
        encoder.copy_buffer_to_buffer(&counted, 0, &counts_here, 0, counted.size());
        card.queue.submit([encoder.finish()]);
        took[9] = millis_since(began);
        card.map(&counts_here, wgpu::MapMode::Read);
        took[10] = millis_since(began);
        counts_here.unmap();
        card.map(&staging, wgpu::MapMode::Write);

        // The first allocates and compiles what the rest find there.
        if run == 0 {
            continue;
        }
        let clocks = [
            &mut gather,
            &mut by_write,
            &mut by_write_done,
            &mut by_staging,
            &mut by_staging_done,
            &mut pass,
            &mut read_back,
            &mut together,
            &mut field_back,
            &mut whole_thread,
            &mut whole,
        ];
        for (clock, took) in clocks.into_iter().zip(took) {
            clock.0.push(took);
        }
        let between = |from: usize| marked[from + 1].wrapping_sub(marked[from]) as f64 * tick;
        copying_on_card.0.push(between(0));
        finding_on_card.0.push(between(2));
        making_on_card.0.push(between(4));
    }

    let name = if shorts == 1 { "16 bits a sample" } else { "32 bits a sample" };
    println!("  the card, {name}, {:.1} MB:", bytes as f64 / 1.0e6);
    println!("    gathering the aprons, on the cores     {}", gather.shown());
    println!("    upload by write_buffer, on the thread  {}", by_write.shown());
    println!("      until the card has it                {}", by_write_done.shown());
    println!("    upload by a mapped buffer, the thread  {}", by_staging.shown());
    println!("      until the card has it                {}", by_staging_done.shown());
    println!("    the two passes alone                   {}", pass.shown());
    println!("    the counts read back alone             {}", read_back.shown());
    println!("    the blocks' voxels read back alone     {}", field_back.shown());
    println!("    upload, passes and counts together     {}", together.shown());
    println!("      of that by the card's clock: copy     {}", copying_on_card.shown());
    println!("                                 vertices  {}", finding_on_card.shown());
    println!("                                 quads     {}", making_on_card.shown());
    println!("    gathered straight into it, the thread  {}", whole_thread.shown());
    println!("      until the counts are here            {}", whole.shown());

    let made = Made {
        counted: card.read(&counted),
        vertices: card.read(&vertices),
        cells: card.read(&cells),
        indices: card.read(&indices),
        room: room as usize,
        index_room: index_room as usize,
    };
    made.held_to(blocks, meshes);
}

/// What the card made, read back.
struct Made {
    counted: Vec<u32>,
    vertices: Vec<u32>,
    cells: Vec<u32>,
    indices: Vec<u32>,
    room: usize,
    index_room: usize,
}

impl Made {
    /// The same cells crossed and the same triangles as the processor's, and
    /// how far apart the vertices are.
    fn held_to(&self, blocks: &[BrickCoord], meshes: &[BrickMesh]) {
        let (mut apart, mut leaning) = (0.0f32, 0.0f32);
        let (mut other_cells, mut other_triangles, mut triangles) = (0usize, 0usize, 0usize);
        for (block, (coord, mesh)) in blocks.iter().zip(meshes).enumerate() {
            let counted = &self.counted[block * COUNTED..][..COUNTED];
            let (indices, vertices) = (counted[0] as usize, counted[5] as usize);
            assert!(vertices <= self.room && indices <= self.index_room, "no room in {coord:?}");
            // The processor keeps no vertices of a block with no triangle.
            if mesh.indices.is_empty() {
                other_triangles += indices / 3;
                continue;
            }
            let cells = &self.cells[block * self.room..][..vertices];
            let slots: HashMap<u32, usize> =
                cells.iter().enumerate().map(|(slot, &cell)| (cell, slot)).collect();
            let theirs: Vec<u32> = mesh
                .cells
                .iter()
                .map(|&cell| {
                    let at = (cell - coord.apron_origin()).as_uvec3();
                    at.x | at.y << 8 | at.z << 16
                })
                .collect();
            other_cells += vertices.abs_diff(theirs.len());
            for (cell, vertex) in theirs.iter().zip(&mesh.vertices) {
                let Some(slot) = slots.get(cell) else {
                    other_cells += 1;
                    continue;
                };
                let six = &self.vertices[(block * self.room + slot) * 6..][..6];
                let six: Vec<f32> = six.iter().map(|&bits| f32::from_bits(bits)).collect();
                let place = Vec3::from_slice(&six[..3]);
                let normal = Vec3::from_slice(&six[3..]);
                apart = apart.max(place.distance(Vec3::from_array(vertex.position)) / VOXEL_SIZE);
                leaning = leaning.max(normal.angle_between(Vec3::from_array(vertex.normal)));
            }
            let in_order = |mut triples: Vec<[u32; 3]>| {
                for triple in &mut triples {
                    let least = (0..3).min_by_key(|&at| triple[at]).unwrap_or(0);
                    triple.rotate_left(least);
                }
                triples.sort_unstable();
                triples
            };
            let ours: Vec<[u32; 3]> = self.indices[block * self.index_room..][..indices]
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| [cells[t[0] as usize], cells[t[1] as usize], cells[t[2] as usize]])
                .collect();
            let processors: Vec<[u32; 3]> = mesh
                .indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| [theirs[t[0] as usize], theirs[t[1] as usize], theirs[t[2] as usize]])
                .collect();
            triangles += processors.len();
            let (ours, processors) = (in_order(ours), in_order(processors));
            other_triangles += ours.len().abs_diff(processors.len());
            other_triangles += ours.iter().filter(|t| processors.binary_search(t).is_err()).count();
        }
        println!(
            "    held to the processor's mesh: {other_cells} cells differ, {other_triangles} of \
             {triangles} triangles, vertices {apart:.5} voxels apart at most, normals {:.4} \
             degrees",
            leaning.to_degrees()
        );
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
        eprintln!("no usable wgpu adapter, skipping the remesh probe");
        return;
    };
    // The limits are the ones the application's device has. The two features
    // are the probe's own, for the card's clock.
    let clock = wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
    let (device, queue) =
        match pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_features: clock,
            ..Default::default()
        })) {
            Ok(opened) => opened,
            Err(refused) => {
                eprintln!("no device with a clock, skipping the remesh probe: {refused}");
                return;
            }
        };
    let info = adapter.get_info();
    println!(
        "remesh probe on {} ({:?}, {} {}), {} threads, the middle of {RUNS} runs in ms, \
         and a tenth from each end",
        info.name,
        info.backend,
        info.driver,
        info.driver_info,
        rayon::current_num_threads()
    );

    let card = Card::new(device, queue);
    let mut renderer = SculptRenderer::new(&card.device, &card.queue, TARGET_FORMAT);
    let mut volume = Volume::new(VOXEL_SIZE);
    volume.seed_sphere(Vec3::ZERO, MODEL_RADIUS);
    volume.take_dirty(&mut Vec::new());

    for (radius, wanted, height) in BATCHES {
        let (stamps, dirty) = blocks_of_a_stroke(&mut volume, radius, wanted, height);
        let mut meshes = vec![BrickMesh::default(); dirty.len()];
        volume.mesh_bricks(&dirty, &mut meshes);
        let crossed: Vec<BrickCoord> = dirty
            .iter()
            .zip(&meshes)
            .filter(|(_, mesh)| !mesh.is_empty())
            .map(|(&coord, _)| coord)
            .collect();
        println!(
            "\n{stamps} stamps of Draw {radius:.2} mm: {} blocks dirtied, {} with a surface",
            dirty.len(),
            crossed.len()
        );
        // Every block the stroke dirtied, as the brief says, and then the ones
        // with a surface alone, were they known for nothing.
        for (what, blocks) in [("all of them", &dirty), ("with a surface", &crossed)] {
            let (took, meshes) = the_processor(&volume, blocks, &card, &mut renderer);
            let bytes: usize =
                meshes.iter().map(|m| m.vertices.len() * 24 + m.indices.len() * 4).sum();
            println!(" {what}, {} blocks:", blocks.len());
            println!("  the processor, {:.1} MB of mesh:", bytes as f64 / 1.0e6);
            println!("    meshing across the cores               {}", took.meshing.shown());
            println!("    upload, on the thread                  {}", took.upload.shown());
            println!("      until the card has it                {}", took.upload_done.shown());
            for samples in [Samples::Floats, Samples::Shorts] {
                the_card(&volume, blocks, &meshes, &card, samples);
            }
        }
    }
}
