// SPDX-License-Identifier: AGPL-3.0-only

// Surface nets over a batch of aprons, for the probe beside this file
// (`remesh.rs`, issue 59). The arithmetic is that of
// `hani-core/src/mesh/nets.rs`. Two passes: a vertex for each cell the
// surface is in, its place taken from its block's count, and then the quads
// of each vertex, looked up through a table from cell to vertex.

struct Probe {
    voxel_size: f32,
    // Vertices a block has room for.
    room: u32,
    // Whether two samples share a word, as 16 bits each.
    packed: u32,
    // Indices a block has room for.
    index_room: u32,
}

// What `draw_indexed_indirect` reads, and the count of vertices.
struct Counted {
    indices: atomic<u32>,
    instances: u32,
    first_index: u32,
    base_vertex: i32,
    first_instance: u32,
    vertices: atomic<u32>,
}

struct Vertex {
    x: f32,
    y: f32,
    z: f32,
    nx: f32,
    ny: f32,
    nz: f32,
}

@group(0) @binding(0) var<uniform> probe: Probe;
@group(0) @binding(1) var<storage, read> samples: array<u32>;
@group(0) @binding(2) var<storage, read> origins: array<vec4<i32>>;
@group(0) @binding(3) var<storage, read_write> counted: array<Counted>;
@group(0) @binding(4) var<storage, read_write> vertices: array<Vertex>;
@group(0) @binding(5) var<storage, read_write> cells: array<u32>;
@group(0) @binding(6) var<storage, read_write> vertex_of: array<u32>;
@group(0) @binding(7) var<storage, read_write> indices: array<u32>;

const DIM = 34u;
const CELLS = 33u;
const APRON = DIM * DIM * DIM;
const ALL_CELLS = CELLS * CELLS * CELLS;

fn sample_at(block: u32, x: u32, y: u32, z: u32) -> f32 {
    let at = x + y * DIM + z * DIM * DIM;
    if probe.packed != 0u {
        let word = samples[(block * APRON + at) >> 1u];
        let both = unpack2x16snorm(word);
        return select(both.x, both.y, (at & 1u) == 1u) * 3.0;
    }
    return bitcast<f32>(samples[block * APRON + at]);
}

fn cell_at(block: u32, x: u32, y: u32, z: u32) -> u32 {
    return block * ALL_CELLS + x + y * CELLS + z * CELLS * CELLS;
}

var<private> count: f32;
var<private> total: vec3<f32>;

// One edge of the cell, from `from_corner` along `along`.
fn edge(d1: f32, d2: f32, from_corner: vec3<f32>, along: vec3<f32>) {
    if (d1 < 0.0) != (d2 < 0.0) {
        count += 1.0;
        total += from_corner + along * (d1 / (d1 - d2));
    }
}

@compute @workgroup_size(33, 7, 1)
fn find_vertices(
    @builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_id) local: vec3<u32>,
) {
    let block = group.x;
    let x = local.x;
    let y = group.y * 7u + local.y;
    let z = group.z;
    if y >= CELLS {
        return;
    }
    let d0 = sample_at(block, x, y, z);
    let d1 = sample_at(block, x + 1u, y, z);
    let d2 = sample_at(block, x, y + 1u, z);
    let d3 = sample_at(block, x + 1u, y + 1u, z);
    let d4 = sample_at(block, x, y, z + 1u);
    let d5 = sample_at(block, x + 1u, y, z + 1u);
    let d6 = sample_at(block, x, y + 1u, z + 1u);
    let d7 = sample_at(block, x + 1u, y + 1u, z + 1u);
    let low = vec4<f32>(d0, d1, d2, d3) < vec4<f32>(0.0);
    let high = vec4<f32>(d4, d5, d6, d7) < vec4<f32>(0.0);
    let some = any(low) || any(high);
    let every = all(low) && all(high);
    if !some || every {
        return;
    }

    let ox = vec3<f32>(1.0, 0.0, 0.0);
    let oy = vec3<f32>(0.0, 1.0, 0.0);
    let oz = vec3<f32>(0.0, 0.0, 1.0);
    count = 0.0;
    total = vec3<f32>(0.0);
    edge(d0, d1, vec3<f32>(0.0), ox);
    edge(d0, d2, vec3<f32>(0.0), oy);
    edge(d0, d4, vec3<f32>(0.0), oz);
    edge(d1, d3, ox, oy);
    edge(d1, d5, ox, oz);
    edge(d2, d3, oy, ox);
    edge(d2, d6, oy, oz);
    edge(d3, d7, ox + oy, oz);
    edge(d4, d5, oz, ox);
    edge(d4, d6, oz, oy);
    edge(d5, d7, ox + oz, oy);
    edge(d6, d7, oy + oz, ox);
    let s = total / count;
    let n = vec3<f32>(1.0) - s;
    var normal = vec3<f32>(
        n.y * n.z * (d1 - d0) + n.y * s.z * (d5 - d4) + s.y * n.z * (d3 - d2) + s.y * s.z * (d7 - d6),
        n.z * n.x * (d2 - d0) + n.z * s.x * (d3 - d1) + s.z * n.x * (d6 - d4) + s.z * s.x * (d7 - d5),
        n.x * n.y * (d4 - d0) + n.x * s.y * (d6 - d2) + s.x * n.y * (d5 - d1) + s.x * s.y * (d7 - d3),
    );
    let long = length(normal);
    normal = select(oy, normal / long, long > 0.0);

    let slot = atomicAdd(&counted[block].vertices, 1u);
    if slot >= probe.room {
        return;
    }
    let origin = vec3<f32>(origins[block].xyz);
    let place = (vec3<f32>(vec3<u32>(x, y, z)) + s + origin) * probe.voxel_size;
    let at = block * probe.room + slot;
    vertices[at] = Vertex(place.x, place.y, place.z, normal.x, normal.y, normal.z);
    cells[at] = x | (y << 8u) | (z << 16u);
    vertex_of[cell_at(block, x, y, z)] = slot;
}

fn place_of(block: u32, slot: u32) -> vec3<f32> {
    let vertex = vertices[block * probe.room + slot];
    return vec3<f32>(vertex.x, vertex.y, vertex.z);
}

fn quad(block: u32, d1: f32, d2: f32, v1: u32, v2: u32, v3: u32, v4: u32) {
    let first = d1 < 0.0;
    if first == (d2 < 0.0) {
        return;
    }
    let a = place_of(block, v1) - place_of(block, v4);
    let b = place_of(block, v2) - place_of(block, v3);
    var q: array<u32, 6>;
    if dot(a, a) < dot(b, b) {
        if !first {
            q = array<u32, 6>(v1, v4, v2, v1, v3, v4);
        } else {
            q = array<u32, 6>(v1, v2, v4, v1, v4, v3);
        }
    } else if !first {
        q = array<u32, 6>(v2, v3, v4, v2, v1, v3);
    } else {
        q = array<u32, 6>(v2, v4, v3, v2, v3, v1);
    }
    let slot = atomicAdd(&counted[block].indices, 6u);
    if slot + 6u > probe.index_room {
        return;
    }
    let at = block * probe.index_room + slot;
    for (var i = 0u; i < 6u; i++) {
        indices[at + i] = q[i];
    }
}

@compute @workgroup_size(64)
fn make_quads(
    @builtin(workgroup_id) group: vec3<u32>,
    @builtin(local_invocation_index) local: u32,
) {
    let block = group.x;
    let slot = group.y * 64u + local;
    if slot >= min(atomicLoad(&counted[block].vertices), probe.room) {
        return;
    }
    let cell = cells[block * probe.room + slot];
    let x = cell & 255u;
    let y = (cell >> 8u) & 255u;
    let z = cell >> 16u;
    let last = CELLS - 1u;
    let here = sample_at(block, x, y, z);
    if y != 0u && z != 0u && x != last {
        quad(block, here, sample_at(block, x + 1u, y, z), slot,
            vertex_of_crossed(block, here, sample_at(block, x + 1u, y, z), x, y - 1u, z),
            vertex_of_crossed(block, here, sample_at(block, x + 1u, y, z), x, y, z - 1u),
            vertex_of_crossed(block, here, sample_at(block, x + 1u, y, z), x, y - 1u, z - 1u));
    }
    if x != 0u && z != 0u && y != last {
        quad(block, here, sample_at(block, x, y + 1u, z), slot,
            vertex_of_crossed(block, here, sample_at(block, x, y + 1u, z), x, y, z - 1u),
            vertex_of_crossed(block, here, sample_at(block, x, y + 1u, z), x - 1u, y, z),
            vertex_of_crossed(block, here, sample_at(block, x, y + 1u, z), x - 1u, y, z - 1u));
    }
    if x != 0u && y != 0u && z != last {
        quad(block, here, sample_at(block, x, y, z + 1u), slot,
            vertex_of_crossed(block, here, sample_at(block, x, y, z + 1u), x - 1u, y, z),
            vertex_of_crossed(block, here, sample_at(block, x, y, z + 1u), x, y - 1u, z),
            vertex_of_crossed(block, here, sample_at(block, x, y, z + 1u), x - 1u, y - 1u, z));
    }
}

// The vertex of a cell round a crossed edge, which has one; for an edge that
// is not crossed the table was not written, and `quad` makes nothing.
fn vertex_of_crossed(block: u32, d1: f32, d2: f32, x: u32, y: u32, z: u32) -> u32 {
    if (d1 < 0.0) == (d2 < 0.0) {
        return 0u;
    }
    return vertex_of[cell_at(block, x, y, z)];
}
