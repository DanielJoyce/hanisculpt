// SPDX-License-Identifier: AGPL-3.0-only

//! The ceiling a project is read and written under, by files: what the
//! reader refuses, where, and that the writer charges what the reader does
//! (issue 529). The rates themselves are pinned in `charge.rs`.

use glam::{IVec3, Vec3};
use proptest::prelude::*;

use super::charge::{BrickOf, Charge};
use super::{
    Charged, MAX_DOCUMENT_BYTES, Progress, ProjectError, ProjectState, Result, Section, Source,
    charged, charged_body, read_within, refuse_bytes, write,
};
use crate::body::Document;
use crate::brick::{Brick, BrickCoord};
use crate::mask::{MaskBrick, MaskField};
use crate::paint::field::PaintBrick;
use crate::paint::layers::{Blend, LayerMeta};
use crate::testing::Noise;
use crate::testing::sections::{RUNS, UNIFORM, layers_section, paint_section, with};
use crate::volume::Volume;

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
    let mut input = Source { input: &mut &bytes[..], left: None };
    let read = read_within(&mut input, &mut Progress::default(), &mut charge);
    (read, charge.total())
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

/// A count is held to its section and to the ceiling as soon as it is read,
/// before a brick is. Eight bytes that claim four thousand million bricks are
/// a section cut short, and not too much paint (issue 824); a hundred bricks
/// that are all there are too much for a ceiling with room for fifty, and
/// none of them is charged.
#[test]
fn a_paint_count_is_held_to_its_section_and_then_to_the_ceiling() {
    let doc = small_doc();
    let limit = bodies_of(&doc) + 50 * BrickOf::Paint.bytes(false);
    let claim = [1u32.to_le_bytes(), u32::MAX.to_le_bytes()].concat();
    let bytes = with(written(&doc, &ProjectState::default()), Section::Paint, &claim);
    let why = read_under(&bytes, limit).0.err().expect("a claim of so much was read");
    assert!(matches!(why, ProjectError::UnreadableSection(Section::Paint)), "{why:?}");

    let hundred = paint_section(&[100], UNIFORM);
    let bytes = with(written(&doc, &ProjectState::default()), Section::Paint, &hundred);
    let (read, charged) = read_under(&bytes, limit);
    assert_eq!(charged, bodies_of(&doc), "a brick was read");
    assert_refused_at((read, charged), Section::Paint, limit);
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
    volume.add_layer("Wash", Blend::Wash).expect("room for a layer");
    let mut wash = volume.layers().metas()[3].clone();
    // Hidden, and charged as shown: it may be at any moment.
    wash.visible = false;
    volume.set_layer_meta(3, wash);
    paint(volume, &[[3, 0, 0], [4, 0, 0]], false);
    let why = "colour over 0..=4, finish over 1..=3, relief over 3..=4";
    assert_eq!(volume.most_composed(), 5 + 3 + 2, "{why}");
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

/// A count or a length that needs more bytes than its file has left is
/// damage, whichever stream it heads and whichever bit of it went: the file
/// is said to be cut short, and not to be a sculpt too large for the ceiling,
/// which would be whole (issue 824). Read with no length known, it is the
/// ceiling's still. And the file as it was opens with its length known.
#[test]
fn a_claim_the_file_has_no_bytes_for_is_damage() {
    let mut doc = small_doc();
    let body = doc.active();
    let volume = doc.volume_mut(body).expect("the body");
    volume.edit_mask(IVec3::splat(-20), IVec3::splat(20), |_, _, _| 200);
    volume.edit_paint(IVec3::splat(-20), IVec3::splat(20), |_, _, _, _| [9, 8, 7, 255]);
    let volume = doc.volume(body).expect("the body");
    let mask_bricks = volume.mask().brick_coords().count() as u64;
    let bytes = written(&doc, &ProjectState::default());
    let whole =
        |bytes: &[u8], length| super::read_under(&mut &bytes[..], length, MAX_DOCUMENT_BYTES);
    let length = Some(bytes.len() as u64);
    assert!(whole(&bytes, length).is_ok(), "the fixture does not open with its length known");

    let word_at = |word: u64, from: usize| {
        let found = bytes[from..].windows(8).position(|eight| eight == word.to_le_bytes());
        from + found.expect("the count is in the file")
    };
    let field = 60 + 8 + 40;
    assert_eq!(word_at(volume.brick_count() as u64, field), field, "the header has another size");
    let tag = Section::Paint.tag();
    let paint = bytes.windows(8).position(|eight| eight == tag).expect("a paint section") + 8;
    let claims = [("field", field), ("mask", word_at(mask_bricks, field + 8)), ("paint", paint)];
    for (what, at) in claims {
        for bit in [28, 40, 63] {
            let mut damaged = bytes.clone();
            damaged[at + bit / 8] ^= 1 << (bit % 8);
            let why = whole(&damaged, length).err().expect("a claim of so much was read");
            assert!(matches!(why, ProjectError::Truncated), "{what}, bit {bit}: {why:?}");
            let (unmeasured, _) = read_under(&damaged, MAX_DOCUMENT_BYTES);
            let why = unmeasured.err().expect("a claim of so much was read");
            assert!(
                matches!(why, ProjectError::TooMuchData { .. } | ProjectError::Truncated),
                "{what}, bit {bit}, with no length: {why:?}"
            );
        }
    }
}

/// A body and a mask of nothing but uniform bricks, the least a brick takes
/// in a file, open with the length known: a claim held to a byte more a brick
/// would refuse a whole file.
#[test]
fn a_file_of_the_smallest_bricks_there_are_opens() {
    let mut volume = Volume::new(0.5);
    let mut mask = MaskField::default();
    for x in 0..40 {
        let coord = BrickCoord(IVec3::new(x, 0, 0));
        volume.insert_brick(coord, Brick::Uniform(-1.0));
        mask.restore_brick(coord, Some(MaskBrick::Uniform(200)));
    }
    volume.replace_mask(mask);
    let bytes = written(&Document::from_volume(volume), &ProjectState::default());
    // The header, the one row, two counts and the mask's flags, and the
    // bricks.
    assert_eq!(bytes.len(), 60 + 8 + 40 + 8 + 9 + 40 * 17 + 40 * 14, "they are not uniform");
    let length = Some(bytes.len() as u64);
    let read = super::read_under(&mut &bytes[..], length, MAX_DOCUMENT_BYTES);
    assert!(read.is_ok(), "{:?}", read.err());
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

/// A document is charged its bodies and nothing beside, each its field, its
/// mask and its paint with what its layers are put together into: so a door
/// that asks what one body adds, and the writer that adds them up, are one
/// measure (issue 607).
#[test]
fn a_document_is_charged_the_sum_of_its_bodies() {
    let doc = painted_and_stacked();
    let of: Vec<_> = doc.bodies().map(|(_, volume)| charged_body(volume)).collect();
    assert_eq!(of.iter().map(|body| body.total()).sum::<u64>(), charged(&doc));
    let [painted, stacked] = of[..] else { panic!("two bodies, not {}", of.len()) };
    let mask = BrickOf::Mask.bytes(true) + BrickOf::Mask.bytes(false);
    assert_eq!((painted.mask, stacked.mask), (mask, 0));
    let paint = 2 * BrickOf::Paint.bytes(true) + 6 * BrickOf::Paint.bytes(false);
    let composed = (5 + 3 + 2) * BrickOf::Paint.bytes(true);
    assert_eq!(stacked.paint, paint + composed, "the layers, and what they are put together into");
    for body in of {
        assert!(body.field > 0);
        assert_eq!(body.without_its_mask() + body.mask, body.total());
    }
}
