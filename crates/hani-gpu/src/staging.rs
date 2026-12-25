// SPDX-License-Identifier: AGPL-3.0-only

//! How the meshes of a frame get to the card (issue 723).
//!
//! `Queue::write_buffer` makes a staging buffer for every call, maps it, and
//! destroys it when the card is done, and a block is three calls. So the
//! pool packs its meshes into **parts** instead: mapped buffers of
//! [`PART_BYTES`], filled one block after another, submitted when full, and
//! mapped again when the card is done with them. There are never more than
//! [`MOST_PARTS`], however large the body.
//!
//! **A mesh is on the card before anything that draws it, and no caller
//! need know.** [`Staging::put`] sends a part when the next block does not
//! fit in it, and `MeshPool::draw` and `MeshPool::draw_body` begin by
//! sending the part that is not full ([`Staging::send`]). The submission is
//! this module's own, so the order in which the copies run is the order of
//! the uploads and depends on nobody's encoder: a block that is meshed twice
//! in a frame, or takes the room that another one gave up, ends with the
//! newer bytes. A recorded copy keeps hold of its buffer, so the pool may
//! grow between two of them.
//!
//! What does not go in a part goes by `write_buffer`: a block larger than a
//! part, one that finds every part still with the card, and in the browser
//! every one. See [`Road`]. **Nothing here waits for the card**, since this is
//! the thread that draws, and a card that has slept through a long
//! computation is slow to answer (issue 739).

use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};

use hani_core::{BrickMesh, Vertex};

use crate::mesh_pool::ATTRIBUTE_BYTES;

/// Bytes in one part: about thirty blocks of a sculpt with a surface, at
/// some 66 KB each. Small enough that the card copies the first ones while
/// the rest are packed. Measured beside other sizes: `docs/PERFORMANCE.md`.
const PART_BYTES: u64 = 2 << 20;

/// The most parts there are at once, so the most memory held here between
/// frames is 8 MiB. When all of them are with the card, the next block goes by
/// `write_buffer`, whose memory `wgpu` holds until the card is done with it.
const MOST_PARTS: usize = 4;

/// The two ways a block's bytes can go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Road {
    /// Packed into mapped parts.
    Parts,
    /// Three `write_buffer`s a block. The browser's: there `wgpu` copies a
    /// mapped range into the program's memory and out again (27.0.1,
    /// `backend/webgpu.rs`), and a thread may not wait for the card. Compiled
    /// everywhere, so that the tests here run it.
    Writes,
}

impl Road {
    const HERE: Self = if cfg!(target_arch = "wasm32") { Self::Writes } else { Self::Parts };
}

/// One block's mesh and where the pool has given it room. The offsets are in
/// bytes.
pub(crate) struct Load<'a> {
    pub mesh: &'a BrickMesh,
    pub vertices: (&'a wgpu::Buffer, u64),
    pub indices: (&'a wgpu::Buffer, u64),
    pub attributes: (&'a wgpu::Buffer, u64),
    /// What is added to each index: the block's first vertex in its buffer.
    /// Absolute, so that a draw's base vertex is zero; an index cannot be 16
    /// bits for it (issue 57).
    pub base: u32,
}

impl Load<'_> {
    /// The bytes of the vertices, of the indices and of the attributes.
    fn sizes(&self) -> [u64; 3] {
        [
            size_of_val(self.mesh.vertices.as_slice()) as u64,
            size_of_val(self.mesh.indices.as_slice()) as u64,
            self.mesh.vertices.len() as u64 * ATTRIBUTE_BYTES,
        ]
    }

    fn pack_indices(&self, into: &mut [u8]) {
        for (four, index) in into.as_chunks_mut::<4>().0.iter_mut().zip(&self.mesh.indices) {
            *four = (index + self.base).to_le_bytes();
        }
    }

    /// Byte 0 the mask, byte 2 the cavity, bytes 1 and 3 spare: the layout
    /// `ATTRIBUTE_BYTES` reserved. Bytes 4 to 7 the paint as it is stored,
    /// sRGB and a coverage. Bytes 8 to 11 the finish, as amounts
    /// (`paint/finish.rs`).
    ///
    /// A mesh made without one of the last three has an empty run of it and
    /// uploads zeros: `hani_core::signals::CAVITY_ABSENT`, which draws flat;
    /// no paint, which draws as clay; and no finish.
    fn pack_attributes(&self, into: &mut [u8]) {
        let mesh = self.mesh;
        let into = into.as_chunks_mut::<{ ATTRIBUTE_BYTES as usize }>().0;
        for (at, (twelve, mask)) in into.iter_mut().zip(&mesh.mask).enumerate() {
            let cavity = mesh.cavity.get(at).copied().unwrap_or_default();
            let [r, g, b, a] = mesh.paint.get(at).copied().unwrap_or_default();
            let [metal, flake, coat, rough] = mesh.finish.get(at).copied().unwrap_or_default();
            *twelve = [*mask, 0, cavity, 0, r, g, b, a, metal, flake, coat, rough];
        }
    }
}

/// The part that is being filled, which is mapped, and the copies out of it.
#[derive(Debug)]
struct Filling {
    buffer: wgpu::Buffer,
    filled: u64,
    copies: wgpu::CommandEncoder,
    /// Kept because a draw is handed no queue.
    queue: wgpu::Queue,
}

/// The parts, wherever they are.
#[derive(Debug)]
struct Parts {
    filling: Option<Filling>,
    /// How many buffers there are.
    made: usize,
    /// Where the card's answer brings a part back: mapped, or `None` for one
    /// that would not map.
    sender: Sender<Option<wgpu::Buffer>>,
    back: Receiver<Option<wgpu::Buffer>>,
}

/// The way of a pool's meshes to the card. See the module.
#[derive(Debug)]
pub(crate) struct Staging {
    road: Road,
    part_bytes: u64,
    most_parts: usize,
    /// Locked because a draw, which sends what is waiting, has the pool
    /// shared.
    parts: Mutex<Parts>,
    /// One block's indices and attributes on their way to `write_buffer`,
    /// kept so that a block allocates nothing.
    packed: Vec<u8>,
}

impl Staging {
    pub fn new() -> Self {
        Self::with(Road::HERE, PART_BYTES, MOST_PARTS)
    }

    /// For the tests, which take either road and parts small enough to fill.
    pub fn with(road: Road, part_bytes: u64, most_parts: usize) -> Self {
        let (sender, back) = channel();
        let parts = Parts { filling: None, made: 0, sender, back };
        Self { road, part_bytes, most_parts, parts: Mutex::new(parts), packed: Vec::new() }
    }

    /// Takes one block's mesh. It is on the card after the next
    /// [`Staging::send`], and after every block that was put before it.
    pub fn put(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, load: &Load<'_>) {
        let sizes = load.sizes();
        let bytes: u64 = sizes.iter().sum();
        let parts = self.parts.get_mut().expect("the parts' lock is poisoned");

        if parts.filling.as_ref().is_some_and(|part| part.filled + bytes > self.part_bytes) {
            parts.send();
        }
        if parts.filling.is_none() && self.road == Road::Parts && bytes <= self.part_bytes {
            parts.filling = parts.next(device, self.part_bytes, self.most_parts).map(|buffer| {
                let label = Some("hani brick uploads");
                let copies =
                    device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label });
                Filling { buffer, filled: 0, copies, queue: queue.clone() }
            });
        }
        match &mut parts.filling {
            Some(part) => part.take(load, sizes),
            // Nothing is waiting in a part here, and `write_buffer` comes
            // before whatever is submitted after it: the order holds.
            None => self.write(queue, load, sizes),
        }
    }

    /// Submits what is waiting. For whatever is about to read the pool.
    pub fn send(&self) {
        self.parts.lock().expect("the parts' lock is poisoned").send();
    }

    /// The copies of the part that is being filled, for a test to give the
    /// card more to do with it.
    #[cfg(test)]
    pub fn copies(&mut self) -> Option<&mut wgpu::CommandEncoder> {
        let parts = self.parts.get_mut().expect("the parts' lock is poisoned");
        parts.filling.as_mut().map(|part| &mut part.copies)
    }

    #[cfg(test)]
    pub fn parts_made(&self) -> usize {
        self.parts.lock().expect("the parts' lock is poisoned").made
    }

    fn write(&mut self, queue: &wgpu::Queue, load: &Load<'_>, sizes: [u64; 3]) {
        let [_, indices, attributes] = sizes.map(|bytes| bytes as usize);
        self.packed.resize(indices + attributes, 0);
        let (indices, attributes) = self.packed.split_at_mut(indices);
        load.pack_indices(indices);
        load.pack_attributes(attributes);
        let vertices = bytemuck::cast_slice::<Vertex, u8>(&load.mesh.vertices);
        queue.write_buffer(load.vertices.0, load.vertices.1, vertices);
        queue.write_buffer(load.indices.0, load.indices.1, indices);
        queue.write_buffer(load.attributes.0, load.attributes.1, attributes);
    }
}

impl Filling {
    /// Packs a block behind the last one and records its three copies.
    fn take(&mut self, load: &Load<'_>, sizes: [u64; 3]) {
        let bytes: u64 = sizes.iter().sum();
        {
            let mut mapped =
                self.buffer.slice(self.filled..self.filled + bytes).get_mapped_range_mut();
            let (vertices, rest) = mapped.split_at_mut(sizes[0] as usize);
            let (indices, attributes) = rest.split_at_mut(sizes[1] as usize);
            vertices.copy_from_slice(bytemuck::cast_slice(&load.mesh.vertices));
            load.pack_indices(indices);
            load.pack_attributes(attributes);
        }
        let mut from = self.filled;
        for ((buffer, at), size) in
            [load.vertices, load.indices, load.attributes].into_iter().zip(sizes)
        {
            self.copies.copy_buffer_to_buffer(&self.buffer, from, buffer, at, size);
            from += size;
        }
        self.filled = from.next_multiple_of(wgpu::MAP_ALIGNMENT);
    }
}

impl Parts {
    /// A mapped part: one that is back, a new one while there are fewer than
    /// `most`, or `None`.
    fn next(&mut self, device: &wgpu::Device, bytes: u64, most: usize) -> Option<wgpu::Buffer> {
        if let Some(part) = self.returned() {
            return Some(part);
        }
        if self.made == most {
            // Asks what the card is done with, and does not wait. Its answers
            // come to the callbacks and not in what is returned.
            let _ = device.poll(wgpu::PollType::Poll);
            return self.returned();
        }
        self.made += 1;
        Some(device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hani brick upload part"),
            size: bytes,
            usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: true,
        }))
    }

    /// The next part that the card is done with, if one is back.
    fn returned(&mut self) -> Option<wgpu::Buffer> {
        while let Ok(part) = self.back.try_recv() {
            if part.is_some() {
                return part;
            }
            self.made -= 1;
        }
        None
    }

    fn send(&mut self) {
        let Some(Filling { buffer, copies, queue, .. }) = self.filling.take() else {
            return;
        };
        buffer.unmap();
        queue.submit([copies.finish()]);
        let sender = self.sender.clone();
        let part = buffer.clone();
        buffer.map_async(wgpu::MapMode::Write, .., move |mapped| {
            // The pool may be gone, and its receiver with it.
            let _ = sender.send(mapped.is_ok().then_some(part));
        });
    }
}
