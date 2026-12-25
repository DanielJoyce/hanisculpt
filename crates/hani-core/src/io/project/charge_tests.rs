// SPDX-License-Identifier: AGPL-3.0-only

//! The ceiling a project is read and written under, by files: what the
//! reader refuses, where, and that the writer charges what the reader does
//! (issue 529). The rates themselves are pinned in `charge.rs`.

use glam::{IVec3, Vec3};
use proptest::prelude::*;

use super::charge::{BrickOf, Charge};
use super::{
    Charged, MAX_DOCUMENT_BYTES, Progress, ProjectError, ProjectState, Result, Section,
    read_within, refuse_bytes, write,
};
use crate::body::Document;
use crate::brick::{BRICK_VOXELS, BrickCoord};
use crate::mask::MaskBrick;
use crate::paint::field::{PaintBrick, PaintField};
use crate::paint::layer_file;
use crate::paint::layers::{Blend, LayerMeta, LayerState};
use crate::testing::Noise;
use crate::volume::Volume;

/// The bytes of a run-length paint brick: one run of one paint over the
/// whole brick. 23 bytes with its coordinate, and 131,072 once read.
const RUNS: u8 = 1;
/// The bytes of a uniform paint brick: one paint. 17 bytes with its
/// coordinate, a map entry once read, and a brick of 131,072 once a stack
/// is put together over it.
const UNIFORM: u8 = 0;

/// A body of a few bricks, to hang sections on.
fn small_doc() -> Document {
    let mut volume = Volume::new(0.5);
    volume.seed_sphere(Vec3::ZERO, 6.0);
    Document::from_volume(volume)
}

fn written(doc: &Document, state: &ProjectState) -> Vec<u8> {
    let mut bytes = Vec::new();
    write(&mut bytes, doc, state).expect("a document this test made is written");
    bytes
}

/// The file read under `limit`, and what the read charged.
fn read_under(bytes: &[u8], limit: u64) -> (Result<(Document, ProjectState)>, u64) {
    let mut charge = Charge::under(limit);
    let read = read_within(&mut &bytes[..], &mut Progress::default(), &mut charge);
    (read, charge.total())
}

/// A paint section in the shape the review of pull request 521 read: for
/// each field, that many bricks of `kind`, at coordinates of their own.
fn paint_section(fields: &[usize], kind: u8) -> Vec<u8> {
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
fn layers_section(layers: usize, paint: &[u8]) -> Vec<u8> {
    let metas = (0..layers).map(|id| LayerMeta::plain(id as u32, "Layer")).collect();
    let fields = vec![PaintField::default(); layers];
    let mut out = layer_file::encode(&[Some(LayerState { metas, fields, active: 0 })])
        .expect("a stack is a section");
    // Its paint is empty, written as a length of nothing: put this in its
    // place.
    out.truncate(out.len() - 8);
    out.extend((paint.len() as u64).to_le_bytes());
    out.extend(paint);
    out
}

/// `bytes` with a section on the end.
fn with(mut bytes: Vec<u8>, section: Section, body: &[u8]) -> Vec<u8> {
    bytes.extend(section.tag());
    bytes.extend((body.len() as u64).to_le_bytes());
    bytes.extend(body);
    bytes
}

/// What the document's bodies cost, which every limit below starts from.
fn bodies_of(doc: &Document) -> u64 {
    refuse_bytes(doc, MAX_DOCUMENT_BYTES).expect("a small document fits")
}

/// Refused past `limit` at `section`, having asked for no more than it.
fn assert_refused_at(read: (Result<(Document, ProjectState)>, u64), section: Section, limit: u64) {
    match read {
        (Err(ProjectError::TooMuchData { at, bytes, limit: said }), charged) => {
            assert_eq!(at, Charged::Section(section));
            assert_eq!(said, limit);
            assert!(bytes > limit, "refused at {bytes}, inside the ceiling of {limit}");
            assert!(charged <= limit, "{charged} bytes were asked for under a ceiling of {limit}");
        }
        (Ok(_), charged) => {
            panic!("read whole under a ceiling of {limit}, having charged {charged}")
        }
        (Err(other), _) => panic!("expected the ceiling's refusal, got {other:?}"),
    }
}

/// The review's file: 2,000 bricks of runs, 46 kB of section that ask for
/// 262 MB. Read under a ceiling with room for 50 of them, it is refused by
/// the paint, by name, having asked for no more than the ceiling. With the
/// paint charged nowhere it was read whole.
#[test]
fn a_file_whose_paint_would_pass_the_ceiling_is_refused_by_its_paint() {
    let doc = small_doc();
    let limit = bodies_of(&doc) + 50 * BrickOf::Paint.bytes(true);
    let bytes = with(
        written(&doc, &ProjectState::default()),
        Section::Paint,
        &paint_section(&[2000], RUNS),
    );
    assert_refused_at(read_under(&bytes, limit), Section::Paint, limit);
}

/// The same through a stack: each layer's paint is charged as the paint is.
/// One plain layer, which is put together into nothing, so that its paint
/// is all there is to refuse.
#[test]
fn a_file_whose_layers_would_pass_the_ceiling_is_refused_by_its_layers() {
    let doc = small_doc();
    let limit = bodies_of(&doc) + 50 * BrickOf::Paint.bytes(true);
    let paint = paint_section(&[2000], RUNS);
    let bytes =
        with(written(&doc, &ProjectState::default()), Section::Layers, &layers_section(1, &paint));
    assert_refused_at(read_under(&bytes, limit), Section::Layers, limit);
}

/// A count no ceiling could hold is refused by the ceiling as soon as it is
/// read, before a brick is: eight bytes that claim four thousand million
/// bricks are too much paint, not a section cut short.
#[test]
fn a_paint_count_past_the_ceiling_is_refused_before_a_brick_is_read() {
    let doc = small_doc();
    let limit = bodies_of(&doc) + 50 * BrickOf::Paint.bytes(true);
    let claim = [1u32.to_le_bytes(), u32::MAX.to_le_bytes()].concat();
    let bytes = with(written(&doc, &ProjectState::default()), Section::Paint, &claim);
    assert_refused_at(read_under(&bytes, limit), Section::Paint, limit);
}

/// The charge is what each brick costs, to the byte: 64 bricks of runs
/// open under a ceiling of exactly what they cost and not under one byte
/// less. So the refusals above are the ceiling's and not the section's.
#[test]
fn paint_is_charged_what_it_costs_to_the_byte() {
    let doc = small_doc();
    let exact = bodies_of(&doc) + 64 * BrickOf::Paint.bytes(true);
    let bytes =
        with(written(&doc, &ProjectState::default()), Section::Paint, &paint_section(&[64], RUNS));
    let (read, charged) = read_under(&bytes, exact);
    let (opened, _) = read.expect("paint at exactly the ceiling opens");
    assert_eq!(charged, exact);
    assert_eq!(opened.volume(opened.active()).expect("the body").paint().bricks().len(), 64);
    assert_refused_at(read_under(&bytes, exact - 1), Section::Paint, exact - 1);
}

/// A stack of uniform bricks is a few bytes a brick in the file, and a
/// whole brick of colour each once it is put together. Its paint fits
/// with room to spare; what it is put together into does not.
#[test]
fn what_a_stack_is_put_together_into_is_charged_before_it_is_restored() {
    let doc = small_doc();
    let paint = paint_section(&[64, 0], UNIFORM);
    let bytes =
        with(written(&doc, &ProjectState::default()), Section::Layers, &layers_section(2, &paint));
    let layers = 64 * BrickOf::Paint.bytes(false);
    let exact = bodies_of(&doc) + layers + 64 * BrickOf::Paint.bytes(true);
    let (read, charged) = read_under(&bytes, exact);
    read.expect("a stack at exactly the ceiling opens");
    assert_eq!(charged, exact);
    let short = exact - BrickOf::Paint.bytes(true);
    assert_refused_at(read_under(&bytes, short), Section::Layers, short);
}

/// One plain layer is its own composite: nothing more is charged for it.
#[test]
fn one_plain_layer_is_charged_nothing_to_put_together() {
    let doc = small_doc();
    let paint = paint_section(&[64], UNIFORM);
    let bytes =
        with(written(&doc, &ProjectState::default()), Section::Layers, &layers_section(1, &paint));
    let exact = bodies_of(&doc) + 64 * BrickOf::Paint.bytes(false);
    let (read, charged) = read_under(&bytes, exact);
    read.expect("one plain layer at exactly the ceiling opens");
    assert_eq!(charged, exact);
}

/// A sculpt painted in one plain layer, with a mask brick of each kind, and
/// a second body with a stack of three: colour, a varnish and a metal, overlapping, so that the colour
/// and the finish each count their own union of bricks.
fn painted_and_stacked() -> Document {
    let mut doc = small_doc();
    let body = doc.active();
    let volume = doc.volume_mut(body).expect("the body");
    volume.begin_stroke();
    volume.edit_paint(IVec3::splat(-20), IVec3::splat(20), |_, at, held, _| {
        if at.x > 0.0 { [200, 30, 20, 255] } else { held }
    });
    volume.end_stroke();
    let mut varied = MaskBrick::dense_filled(200);
    varied.make_dense()[7] = 90;
    for (x, brick) in [(0, varied), (1, MaskBrick::Uniform(120))] {
        volume.mask_mut_unrecorded().restore_brick(BrickCoord::new(x, 0, 0), Some(brick));
    }
    let stats = volume.stats();
    assert_eq!((stats.mask_bricks, stats.mask_dense_bricks), (2, 1));
    let mut second = Volume::new(0.5);
    second.seed_sphere(Vec3::new(40.0, 0.0, 0.0), 5.0);
    let second = doc.add_body("Stack", second);
    let volume = doc.volume_mut(second).expect("the second body");
    let paint = |volume: &mut Volume, coords: &[[i32; 3]], dense: bool| {
        for &[x, y, z] in coords {
            let brick = if dense {
                let mut brick = PaintBrick::dense_filled([10, 20, 30, 255]);
                brick.make_dense()[7] = [90, 80, 70, 255];
                brick
            } else {
                PaintBrick::Uniform([40, 50, 60, 255])
            };
            volume.paint_mut().insert(BrickCoord::new(x, y, z), brick);
        }
    };
    paint(volume, &[[0, 0, 0], [1, 0, 0]], true);
    volume.add_layer("Varnish", Blend::Varnish).expect("room for a layer");
    paint(volume, &[[1, 0, 0], [2, 0, 0]], false);
    volume.add_layer("Metal", Blend::Normal).expect("room for a layer");
    let mut metal = volume.layers().metas()[2].clone();
    metal.metal = true;
    volume.set_layer_meta(2, metal);
    paint(volume, &[[2, 0, 0], [3, 0, 0]], false);
    assert_eq!(volume.most_composed(), 4 + 3, "colour over 0..=3, finish over 1..=3");
    doc
}

/// The writer charges what the reader does, at the same rates and in the
/// same order, and refuses where the reader would: by the bodies, then the
/// paint, then the layers.
#[test]
fn the_writer_charges_what_the_reader_does_and_refuses_where_it_would() {
    let doc = painted_and_stacked();
    let total = refuse_bytes(&doc, MAX_DOCUMENT_BYTES).expect("it fits");
    let bytes = written(&doc, &ProjectState::default());
    let (read, charged) = read_under(&bytes, MAX_DOCUMENT_BYTES);
    read.expect("it opens");
    assert_eq!(charged, total);

    let stats: Vec<_> = doc.bodies().map(|(_, volume)| volume.stats()).collect();
    let bodies: u64 = stats
        .iter()
        .map(|stats| {
            stats.dense_bricks as u64 * BrickOf::Field.bytes(true)
                + stats.uniform_bricks as u64 * BrickOf::Field.bytes(false)
                + stats.mask_dense_bricks as u64 * BrickOf::Mask.bytes(true)
                + (stats.mask_bricks - stats.mask_dense_bricks) as u64 * BrickOf::Mask.bytes(false)
        })
        .sum();
    let paint = stats[0].paint_dense_bricks as u64 * BrickOf::Paint.bytes(true)
        + (stats[0].paint_bricks - stats[0].paint_dense_bricks) as u64
            * BrickOf::Paint.bytes(false);
    assert!(paint > 0, "the fixture's first body took no paint");
    for (limit, at) in [
        (bodies - 1, Charged::Bodies),
        (bodies + paint - 1, Charged::Section(Section::Paint)),
        (total - 1, Charged::Section(Section::Layers)),
    ] {
        match refuse_bytes(&doc, limit) {
            Err(ProjectError::TooMuchData { at: found, limit: said, .. }) => {
                assert_eq!((found, said), (at, limit));
            }
            other => {
                panic!("the writer under {limit}: expected a refusal at {at:?}, got {other:?}")
            }
        }
        match read_under(&bytes, limit).0 {
            Err(ProjectError::TooMuchData { at: found, .. }) => assert_eq!(found, at),
            Ok(_) => panic!("the reader under {limit}: opened"),
            Err(other) => panic!("the reader under {limit}: {other:?}"),
        }
    }
}

/// A body's only layer is charged to the section it is written in: a locked one
/// goes with the layers, though it is seen as a plain one is, and one that says
/// nothing of its own goes as paint.
#[test]
fn a_lone_layer_is_charged_where_it_is_written() {
    for (locked, section) in [(false, Section::Paint), (true, Section::Layers)] {
        let mut doc = small_doc();
        let volume = doc.volume_mut(doc.active()).expect("a body");
        volume.edit_paint(IVec3::splat(-20), IVec3::splat(20), |_, _, _, _| [200, 30, 20, 255]);
        let meta = volume.layers().metas().remove(0);
        volume.set_layer_meta(0, LayerMeta { locked, ..meta });
        let limit = bodies_of(&doc) - 1;
        match refuse_bytes(&doc, limit) {
            Err(ProjectError::TooMuchData { at, .. }) => {
                assert_eq!(at, Charged::Section(section), "locked: {locked}");
            }
            other => panic!("locked: {locked}: expected a refusal, got {other:?}"),
        }
        let bytes = written(&doc, &ProjectState::default());
        assert_refused_at(read_under(&bytes, limit), section, limit);
    }
}

/// A painted sculpt still opens under the real ceiling and comes back as
/// it was written.
#[test]
fn a_painted_and_stacked_document_still_opens_and_round_trips() {
    let doc = painted_and_stacked();
    let bytes = written(&doc, &ProjectState::default());
    let (opened, _) = super::read(&mut bytes.as_slice()).expect("it opens");
    assert_eq!(
        written(&opened, &ProjectState::default()),
        bytes,
        "it did not come back as written"
    );
}

/// A file with every section, damaged seven ways eight hundred times each,
/// read under a ceiling of exactly what it costs whole. Whatever a mutant
/// is, the read never charges past the ceiling, and a document it opens
/// holds no more than was charged for it: the writer's census of it, which
/// counts at the same rates, comes to no more than the reader's charge.
///
/// A brick read twice is charged twice and kept once, a brick of runs that
/// is one paint is charged whole and kept as one, and paint for a body
/// that has a stack is charged and then let go: so what is held may be
/// less than what was charged, and never more.
#[test]
fn no_damaged_file_is_held_past_what_it_was_charged() {
    let super::tests::Sectioned { bytes: valid, at: sections, .. } = super::tests::sectioned();
    let (read, limit) = read_under(&valid, MAX_DOCUMENT_BYTES);
    read.expect("the file with every section opens");
    let (mut opened, mut ceiling) = (0, 0);
    for strategy in 0..7_u64 {
        for run in 0..800_u64 {
            let mut noise = Noise::seeded(strategy << 32 | run | 1);
            let mut bytes = valid.clone();
            let in_sections = |noise: &mut Noise| sections + noise.below(valid.len() - sections);
            match strategy {
                // A few bits flipped anywhere.
                0 => {
                    for _ in 0..1 + noise.below(8) {
                        let at = noise.below(bytes.len());
                        bytes[at] ^= 1 << noise.below(8);
                    }
                }
                // Cut short anywhere.
                1 => bytes.truncate(noise.below(bytes.len())),
                // A run of bytes anywhere replaced with noise.
                2 => {
                    let at = noise.below(bytes.len());
                    let run = noise.below(256).min(bytes.len() - at);
                    for slot in &mut bytes[at..at + run] {
                        *slot = noise.byte();
                    }
                }
                // A count among the sections made large: a brick count, a
                // run count, a layer count, a length.
                3 => {
                    let at = in_sections(&mut noise).min(bytes.len() - 4);
                    let large = [u32::MAX, 1 << 20, 2000, 65_536][noise.below(4)];
                    bytes[at..at + 4].copy_from_slice(&large.to_le_bytes());
                }
                // A byte among the sections made a brick's kind: uniform,
                // runs or whole.
                4 => {
                    let at = in_sections(&mut noise);
                    bytes[at] = noise.below(3) as u8;
                }
                // A stretch of the sections copied over another, so that
                // bricks come twice and in the wrong places.
                5 => {
                    let from = in_sections(&mut noise);
                    let to = in_sections(&mut noise);
                    let run = noise.below(64).min(bytes.len() - from).min(bytes.len() - to);
                    let copied = bytes[from..from + run].to_vec();
                    bytes[to..to + run].copy_from_slice(&copied);
                }
                // The review's section, or a stack of uniform bricks, put
                // after the file's own, sized about the ceiling.
                _ => {
                    let bricks = 1 + noise.below(64);
                    let kind = noise.below(2) as u8;
                    bytes.truncate(sections);
                    bytes = with(bytes, Section::Paint, &paint_section(&[bricks, bricks], kind));
                    // A stack for the first body; the second is plain.
                    let mut stack = layers_section(2, &paint_section(&[bricks, 0], kind));
                    stack[0..4].copy_from_slice(&2_u32.to_le_bytes());
                    stack.push(0);
                    bytes = with(bytes, Section::Layers, &stack);
                }
            }
            let (read, charged) = read_under(&bytes, limit);
            assert!(
                charged <= limit,
                "strategy {strategy} run {run}: charged {charged} past {limit}"
            );
            match read {
                Ok((loaded, _)) => {
                    opened += 1;
                    let held = refuse_bytes(&loaded, u64::MAX).expect("no ceiling");
                    assert!(
                        held <= charged,
                        "strategy {strategy} run {run}: holds {held} and was charged {charged}"
                    );
                }
                Err(ProjectError::TooMuchData { bytes: over, limit: said, .. }) => {
                    ceiling += 1;
                    assert_eq!(said, limit);
                    assert!(over > limit, "strategy {strategy} run {run}: refused inside");
                }
                Err(_) => {}
            }
        }
    }
    // The corpus reaches both outcomes, or it says nothing of them.
    assert!(opened > 100, "only {opened} of 5,600 mutants opened");
    assert!(ceiling > 100, "only {ceiling} of 5,600 mutants met the ceiling");
}

/// A body as the property below draws it: each layer's blend, whether it
/// is a metal, and its bricks with their kinds (uniform, one paint as a
/// whole brick, or varied), the first layer at the bottom.
#[derive(Debug, Clone)]
struct Drawn {
    layers: Vec<DrawnLayer>,
}

/// One layer as drawn: an index into [`Blend::ALL`], whether it is a metal,
/// and its bricks, each a coordinate and a kind.
#[derive(Debug, Clone)]
struct DrawnLayer {
    blend: usize,
    metal: bool,
    bricks: Vec<([i32; 3], u8)>,
}

fn drawn() -> impl Strategy<Value = Drawn> {
    let brick = (prop::array::uniform3(0..4_i32), 0..3_u8);
    let layer = (0..Blend::ALL.len(), any::<bool>(), prop::collection::vec(brick, 0..6))
        .prop_map(|(blend, metal, bricks)| DrawnLayer { blend, metal, bricks });
    prop::collection::vec(layer, 1..4).prop_map(|layers| Drawn { layers })
}

fn build(bodies: &[Drawn]) -> Document {
    let mut doc = small_doc();
    for (index, body) in bodies.iter().enumerate() {
        let id = if index == 0 {
            doc.active()
        } else {
            let mut volume = Volume::new(0.5);
            volume.seed_sphere(Vec3::new(40.0 * index as f32, 0.0, 0.0), 4.0);
            doc.add_body(format!("Body {index}"), volume)
        };
        let volume = doc.volume_mut(id).expect("the body");
        for (at, &DrawnLayer { blend, metal, ref bricks }) in body.layers.iter().enumerate() {
            if at > 0 {
                volume.add_layer(format!("Layer {at}"), Blend::Normal).expect("room");
            }
            // The first layer of a body is left as it was made, plain, unless
            // it is drawn otherwise: a body with no stack at all is drawn too.
            if at > 0 || blend > 0 || metal {
                let meta = LayerMeta {
                    blend: Blend::ALL[blend],
                    metal,
                    ..volume.layers().metas()[at].clone()
                };
                volume.set_layer_meta(at, meta);
            }
            volume.begin_stroke();
            for &([x, y, z], kind) in bricks {
                let brick = match kind {
                    0 => PaintBrick::Uniform([x as u8 * 40 + 1, 9, 9, 255]),
                    1 => PaintBrick::dense_filled([9, y as u8 * 40 + 1, 9, 255]),
                    _ => {
                        let mut brick = PaintBrick::dense_filled([9, 9, 9, 255]);
                        for (voxel, slot) in brick.make_dense().iter_mut().enumerate() {
                            *slot = [voxel as u8, (voxel >> 8) as u8, z as u8, 255];
                        }
                        brick
                    }
                };
                volume.paint_mut().insert(BrickCoord::new(x, y, z), brick);
            }
            volume.end_stroke();
        }
    }
    doc
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// For any document painted in layers of uniform, one-paint and varied
    /// bricks, over bodies plain and stacked, of any blends and finishes:
    /// what the reader charges is what the writer charged, and both refuse
    /// it one byte under that, by the same part.
    #[test]
    fn the_reader_charges_what_the_writer_does(bodies in prop::collection::vec(drawn(), 1..4)) {
        let doc = build(&bodies);
        let total = refuse_bytes(&doc, MAX_DOCUMENT_BYTES).expect("a small document fits");
        let bytes = written(&doc, &ProjectState::default());
        let (read, charged) = read_under(&bytes, MAX_DOCUMENT_BYTES);
        prop_assert!(read.is_ok(), "{:?}", read.err());
        prop_assert_eq!(charged, total);
        let writer = match refuse_bytes(&doc, total - 1) {
            Err(ProjectError::TooMuchData { at, .. }) => at,
            other => return Err(TestCaseError::fail(format!("the writer: {other:?}"))),
        };
        let reader = match read_under(&bytes, total - 1).0 {
            Err(ProjectError::TooMuchData { at, .. }) => at,
            other => return Err(TestCaseError::fail(format!("the reader: {:?}", other.err()))),
        };
        prop_assert_eq!(writer, reader);
    }
}
