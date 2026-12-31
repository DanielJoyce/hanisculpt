// SPDX-License-Identifier: AGPL-3.0-only

//! Pictures of the catch preview and the brush ring, rendered offscreen by
//! the viewport's own renderer, to look at: the faults issue 240 is about
//! were found on a screen, and what they are fixed to is judged there too.
//!
//! Each test here is a picture and not a claim, run by hand on a machine
//! with a graphics adapter:
//! `HANI_DUMP_PREVIEW=<directory> cargo nextest run -p hani-app --run-ignored only --no-capture pictures_of`.

use glam::{Mat4, Vec2, Vec3};
use hani_core::solid::Form;
use hani_core::{BrickCoord, BrickMesh, MeshScratch, Volume};
use hani_gpu::{
    Frustum, OverlayBatch, PixelRect, SculptRenderer, SlotKey, THE_ONLY_BODY, Uniforms,
};

use super::adding::Insert;
use super::test_support::SIZE;
use super::*;
use crate::cursor::CursorMood;
use crate::message::{PointerButton, PointerEvent};

const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

struct Camera {
    eye: Vec3,
    target: Vec3,
}

impl Camera {
    fn view(&self) -> Mat4 {
        glam::camera::rh::view::look_at_mat4(self.eye, self.target, Vec3::Y)
    }

    fn view_projection(&self) -> Mat4 {
        let distance = self.eye.distance(self.target);
        glam::camera::rh::proj::directx::perspective(
            35f32.to_radians(),
            WIDTH as f32 / HEIGHT as f32,
            // As the viewport's camera has it (`camera.rs`).
            distance * 0.01,
            distance * 4.0,
        ) * self.view()
    }
}

/// Render `volume` and `overlay` from `camera` and write the picture to
/// `<HANI_DUMP_PREVIEW>/<name>.png`. Nothing where there is no directory,
/// or no adapter and none is required.
fn picture(name: &str, volume: &Volume, overlay: &OverlayBatch, camera: &Camera) {
    let Some(directory) = std::env::var_os("HANI_DUMP_PREVIEW") else {
        eprintln!("HANI_DUMP_PREVIEW is not set: no picture of {name}");
        return;
    };
    let Some(gpu) = hani_gpu::testing::device_or_skip(&format!("picture of {name}")) else {
        return;
    };
    let (device, queue) = (gpu.device(), gpu.queue());
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("picture"),
        size: wgpu::Extent3d { width: WIDTH, height: HEIGHT, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let mut renderer = SculptRenderer::new(device, queue, FORMAT);
    renderer.resize(device, WIDTH, HEIGHT);
    let view_projection = camera.view_projection();
    renderer.write_uniforms(
        queue,
        &Uniforms {
            view_projection: view_projection.to_cols_array_2d(),
            view: camera.view().to_cols_array_2d(),
            srgb_target: 1,
            ..Uniforms::default()
        },
    );
    let mut coords: Vec<BrickCoord> = Vec::new();
    for coord in volume.brick_coords() {
        for index in 0..27 {
            let step = glam::IVec3::new(index % 3, index / 3 % 3, index / 9) - glam::IVec3::ONE;
            coords.push(BrickCoord(coord.0 + step));
        }
    }
    coords.sort_unstable_by_key(|coord| (coord.0.z, coord.0.y, coord.0.x));
    coords.dedup();
    let (mut scratch, mut mesh) = (MeshScratch::new(), BrickMesh::default());
    for coord in coords {
        volume.mesh_drawn(coord, false, &mut scratch, &mut mesh);
        renderer.upload_brick(device, queue, SlotKey { body: THE_ONLY_BODY, coord }, &mesh);
    }
    renderer.write_overlay(device, queue, overlay, view_projection);

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder
        .begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("background"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.6, g: 0.6, b: 0.62, a: 1.0 }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        })
        .forget_lifetime();
    renderer.render(
        &mut encoder,
        &view,
        PixelRect { x: 0, y: 0, width: WIDTH, height: HEIGHT },
        &Frustum::from_view_projection(view_projection),
    );
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = (WIDTH * 4).div_ceil(align) * align;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: (padded * HEIGHT) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &target,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(HEIGHT),
            },
        },
        wgpu::Extent3d { width: WIDTH, height: HEIGHT, depth_or_array_layers: 1 },
    );
    queue.submit([encoder.finish()]);
    let slice = readback.slice(..);
    slice.map_async(wgpu::MapMode::Read, |result| result.expect("readback"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let mapped = slice.get_mapped_range();
    let mut pixels = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    for row in 0..HEIGHT {
        let start = (row * padded) as usize;
        pixels.extend_from_slice(&mapped[start..start + (WIDTH * 4) as usize]);
    }
    drop(mapped);
    let path = std::path::Path::new(&directory).join(format!("{name}.png"));
    ::image::RgbaImage::from_raw(WIDTH, HEIGHT, pixels).expect("a picture").save(&path).unwrap();
    eprintln!("wrote {}", path.display());
}

fn update(app: &mut Hani, message: Message) {
    drop(app.update(message));
    app.handle_moves();
}

fn drag(app: &mut Hani, from: Vec2, to: Vec2) {
    let at = |point: Vec2| iced::Vector::new(point.x, point.y);
    let pointer = |app: &mut Hani, event| update(app, Message::Pointer(event));
    pointer(
        app,
        PointerEvent::Pressed { button: PointerButton::Left, position: at(from), size: SIZE },
    );
    for step in 1..=12 {
        let position = at(from.lerp(to, step as f32 / 12.0));
        pointer(app, PointerEvent::Moved { position, size: SIZE });
    }
    pointer(app, PointerEvent::Released { button: PointerButton::Left });
}

/// The ball the application opens with, with three horns set down on it
/// as the lead's picture had them, joined softly as the insert brush joins.
fn ball_with_horns() -> Hani {
    let mut app = test_support::app();
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Cone)))));
    let middle = Vec2::new(400.0, 300.0);
    for (from, to) in [
        (middle + Vec2::new(-40.0, -10.0), middle + Vec2::new(-110.0, -30.0)),
        (middle + Vec2::new(40.0, -10.0), middle + Vec2::new(110.0, -30.0)),
        (middle + Vec2::new(0.0, 45.0), middle + Vec2::new(30.0, 110.0)),
    ] {
        drag(&mut app, from, to);
    }
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    app
}

/// The catch preview at `hover` with `touch`, over the app's body, looked
/// at from along the surface's normal there.
fn preview_picture(name: &str, app: &mut Hani, hover: Vec3, radius: f32, touch: PaintTouch) {
    update(app, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
    update(app, Message::PaintTouch(PaintTouchMessage::Chosen(touch)));
    app.brush.radius = radius;
    app.hover = Some(hover);
    let mut overlay = OverlayBatch::default();
    let brush = app.effective_brush();
    crate::cursor::build(
        &mut overlay,
        app.doc.active_volume(),
        &brush,
        app.profile_for(brush),
        hani_core::Symmetry::OFF,
        Vec3::ZERO,
        Some(hover),
        CursorMood::Add,
        30.0,
    );
    app.add_catch_preview(&mut overlay);
    let volume = app.doc.active_volume();
    let normal = volume.gradient_world(hover).normalize_or(Vec3::Y);
    let side = normal.any_orthonormal_vector();
    let camera = Camera { eye: hover + (normal * 0.85 + side * 0.5) * radius * 4.0, target: hover };
    picture(name, volume, &overlay, &camera);
}

/// The sponge's and the drybrush's previews on the untouched ball, where
/// the squares overlapped in zigzag rows, and over the horns, where they
/// stood off like scales.
#[test]
#[ignore = "pictures, to look at: run by hand"]
fn pictures_of_the_catch_preview() {
    let mut plain = test_support::app();
    let volume = plain.doc.active_volume();
    let tilted = hani_core::raycast(volume, Vec3::new(9.0, 60.0, 14.0), -Vec3::Y, 120.0)
        .expect("the ball")
        .position;
    preview_picture("sponge-ball", &mut plain, tilted, 3.0, PaintTouch::Sponge);
    preview_picture("drybrush-ball", &mut plain, tilted, 3.0, PaintTouch::Drybrush);
    let mut horns = ball_with_horns();
    let hover = horns.hover.unwrap_or(Vec3::new(0.0, 30.0, 0.0));
    let top = hani_core::raycast(
        horns.doc.active_volume(),
        hover + Vec3::Y * 30.0 + Vec3::Z * 4.0,
        -Vec3::Y,
        80.0,
    )
    .map_or(hover, |hit| hit.position);
    preview_picture("sponge-horns", &mut horns, top, 6.0, PaintTouch::Sponge);
    preview_picture("drybrush-horns", &mut horns, top, 6.0, PaintTouch::Drybrush);
}

/// The ring over a small body under each mood, the brush larger than the
/// body so that a stretch of the outer ring is off it, beside the inner
/// falloff ring: the faint stretch has to read as the outer ring's.
#[test]
#[ignore = "pictures, to look at: run by hand"]
fn pictures_of_the_ring() {
    let mut volume = Volume::new(0.1);
    volume.seed_sphere(Vec3::ZERO, 3.0);
    let top = Vec3::new(0.0, 3.0, 0.0);
    for (name, mood, radius) in [
        ("add", CursorMood::Add, 4.0),
        ("subtract", CursorMood::Subtract, 4.0),
        ("select", CursorMood::Selecting, 4.0),
        ("mask", CursorMood::Masking, 4.0),
        ("select-on-the-ball", CursorMood::Selecting, 2.0),
    ] {
        let mut overlay = OverlayBatch::default();
        let brush = hani_core::Brush { radius, ..hani_core::Brush::default() };
        crate::cursor::build(
            &mut overlay,
            &volume,
            &brush,
            hani_core::brush::compound::Profile::of(brush.falloff),
            hani_core::Symmetry::OFF,
            Vec3::ZERO,
            Some(top),
            mood,
            3.0,
        );
        let camera = Camera { eye: Vec3::new(1.5, 16.0, 6.0), target: Vec3::ZERO };
        picture(&format!("ring-{name}"), &volume, &overlay, &camera);
    }
}

/// The Smooth touch over paint (issue 575): two colours side by side, each
/// laid in strokes that overlap, before a blend, after one pass of it along
/// where they meet, and after five. The strength is the one the touch
/// starts with. The colours should run into each other with no colour of
/// neither between them, and the shading of the ball should not move.
#[test]
#[ignore = "pictures, to look at: run by hand"]
fn pictures_of_a_blend() {
    let middle = Vec2::new(400.0, 300.0);
    let mut app = test_support::app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
    update(&mut app, Message::Painting(PaintingMessage::Opacity(1.0)));
    app.brush.radius = 5.0;
    for (colour, side) in [([178, 34, 34], -1.0), ([240, 200, 40], 1.0)] {
        update(&mut app, Message::Painting(PaintingMessage::Colour(colour)));
        update(&mut app, Message::Painting(PaintingMessage::Mode(PaintMode::Paint)));
        for pass in 0..4 {
            let x = side * (18.0 + 22.0 * pass as f32);
            drag(&mut app, middle + Vec2::new(x, -70.0), middle + Vec2::new(x, 70.0));
        }
    }
    app.brush.radius = 8.0;
    let (eye, target) = (app.camera.eye(), app.camera.target);
    let camera = Camera { eye: target + (eye - target) * 0.6, target };
    let shown = |name: &str, app: &Hani| {
        picture(name, app.doc.active_volume(), &OverlayBatch::default(), &camera);
    };
    shown("blend-before", &app);
    update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Smooth)));
    for pass in 0..5 {
        drag(&mut app, middle + Vec2::new(0.0, -70.0), middle + Vec2::new(0.0, 70.0));
        if pass == 0 {
            shown("blend-one-pass", &app);
        }
    }
    shown("blend-five-passes", &app);
}
