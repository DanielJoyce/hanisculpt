// SPDX-License-Identifier: AGPL-3.0-only

//! Sections of a project file put together by hand: small ones that ask a
//! reader for a great deal of memory, which no document a test could afford
//! to build would write.

use glam::Vec3;

use crate::body::Document;
use crate::brick::BRICK_VOXELS;
use crate::io::project::charge::BrickOf;
use crate::io::project::streams::Wanted;
use crate::io::project::{ProjectState, Section, write};
use crate::paint::field::PaintField;
use crate::paint::layer_file;
use crate::paint::layers::{LayerMeta, LayerState};
use crate::volume::Volume;

/// The bytes of a run-length paint brick: one run of one paint over the
/// whole brick. 23 bytes with its coordinate, and 131,072 once read.
pub(crate) const RUNS: u8 = 1;
/// The bytes of a uniform paint brick: one paint. 17 bytes with its
/// coordinate, a map entry once read, and a brick of 131,072 once a stack
/// is put together over it.
pub(crate) const UNIFORM: u8 = 0;

/// A paint section in the shape the review of pull request 521 read: for
/// each field, that many bricks of `kind`, at coordinates of their own.
pub(crate) fn paint_section(fields: &[usize], kind: u8) -> Vec<u8> {
    let mut out = (fields.len() as u32).to_le_bytes().to_vec();
    for &bricks in fields {
        out.extend((bricks as u32).to_le_bytes());
        for index in 0..bricks as i32 {
            for component in [index % 16, index / 16 % 16, index / 256] {
                out.extend(component.to_le_bytes());
            }
            out.push(kind);
            if kind == RUNS {
                out.extend(1_u32.to_le_bytes());
                out.extend((BRICK_VOXELS as u16).to_le_bytes());
            }
            out.extend([200, 30, 20, 255]);
        }
    }
    out
}

/// A layers' section for one body: a stack of plain layers, `paint` the
/// paint section of one field a layer.
pub(crate) fn layers_section(layers: usize, paint: &[u8]) -> Vec<u8> {
    let metas = (0..layers).map(|id| LayerMeta::plain(id as u32, "Layer")).collect();
    let fields = vec![PaintField::default(); layers];
    let stack = [Some(LayerState { metas, fields, active: 0 })];
    let mut out = layer_file::encode_while(&stack, Wanted(&|| true))
        .ok()
        .flatten()
        .expect("a stack is a section");
    // Its paint is empty, written as a length of nothing: put this in its
    // place.
    out.truncate(out.len() - 8);
    out.extend((paint.len() as u64).to_le_bytes());
    out.extend(paint);
    out
}

/// `bytes` with a section on the end.
pub(crate) fn with(mut bytes: Vec<u8>, section: Section, body: &[u8]) -> Vec<u8> {
    bytes.extend(section.tag());
    bytes.extend((body.len() as u64).to_le_bytes());
    bytes.extend(body);
    bytes
}

/// A whole project with nothing wrong with it that comes to a little over
/// `memory` bytes when it is opened: 17 bytes of file for every 131,072.
///
/// A small body under two plain layers of paint, the lower one of uniform
/// bricks. The bricks are map entries as they are read, and the stack is
/// charged whole, before any of it is put together. So a reader held to
/// `memory` or less refuses the file having taken next to nothing, and a
/// test can ask about gigabytes. A reader that is not does take them.
pub fn project_that_comes_to(memory: u64) -> Vec<u8> {
    let bricks = memory / BrickOf::Paint.bytes(true) + 1;
    let mut volume = Volume::new(0.5);
    volume.seed_sphere(Vec3::ZERO, 6.0);
    let mut bytes = Vec::new();
    write(&mut bytes, &Document::from_volume(volume), &ProjectState::default())
        .expect("a small document is written");
    let paint = paint_section(&[bricks as usize, 0], UNIFORM);
    with(bytes, Section::Layers, &layers_section(2, &paint))
}
