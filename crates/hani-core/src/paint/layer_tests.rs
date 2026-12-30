// SPDX-License-Identifier: AGPL-3.0-only

//! Layers on a body: what a stroke, an undo, a move, a split and the file
//! do to a stack. See [`super::layers`].

use glam::{IVec3, Vec3};
use proptest::prelude::*;

use super::field::{BARE, PaintField, Rgba};
use super::layers::{Blend, CLAY, LayerMeta, composite_voxel};
use crate::body::Document;
use crate::undo::{Change, Entry, History};
use crate::volume::Volume;

const RED: Rgba = [200, 30, 20, 255];
const BLUE: Rgba = [20, 40, 210, 128];
const ON: IVec3 = IVec3::new(12, 0, 0);

fn ball() -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(Vec3::ZERO, 12.0);
    volume
}

fn coat(volume: &mut Volume, rgba: Rgba) {
    volume.edit_paint(IVec3::splat(-20), IVec3::splat(20), |_, _, _, _| rgba);
}

/// Each layer's paint at a cell, bottom to top.
fn at(volume: &Volume, cell: IVec3) -> Vec<Rgba> {
    volume.layer_fields().iter().map(|field| field.at(cell)).collect()
}

/// Red on the bottom layer, a half blue wash over it on a second.
fn two_layers() -> Volume {
    let mut volume = ball();
    coat(&mut volume, RED);
    volume.add_layer("Wash", Blend::Wash).expect("room");
    coat(&mut volume, BLUE);
    volume
}

fn drained(volume: &mut Volume) {
    let mut dirty = Vec::new();
    volume.take_dirty(&mut dirty);
}

/// A stroke goes to the active layer only, and its undo takes it off that
/// layer only.
#[test]
fn a_stroke_goes_to_the_active_layer_and_comes_off_it() {
    let mut volume = two_layers();
    assert_eq!(at(&volume, ON), vec![RED, BLUE]);
    volume.set_active_layer(0);
    assert_eq!(volume.paint().at(ON), RED, "the active layer is not the volume's paint");

    volume.begin_stroke();
    coat(&mut volume, [0, 200, 0, 255]);
    let edit = volume.end_stroke().expect("a stroke");
    assert_eq!(at(&volume, ON), vec![[0, 200, 0, 255], BLUE]);
    let redo = volume.apply_edit(edit);
    assert_eq!(at(&volume, ON), vec![RED, BLUE], "undo touched the wrong layer");
    volume.apply_edit(redo);
    assert_eq!(at(&volume, ON), vec![[0, 200, 0, 255], BLUE]);
}

/// **No door changes the stack, or which layer is active, while a stroke is
/// open** (issue 684): the stroke's record of the active layer would go on
/// under the other's name, and an undo put one layer's bricks into another.
/// Each does with the stroke over.
#[test]
#[cfg(debug_assertions)]
fn the_stack_does_not_change_while_a_stroke_is_open() {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    type Door = (&'static str, fn(&mut Volume));
    let doors: [Door; 12] = [
        ("restore_layers", |volume| drop(volume.restore_layers(two_layers().layer_state()))),
        ("add_layer", |volume| assert!(volume.add_layer("Over", Blend::Normal).is_some())),
        ("duplicate_layer", |volume| assert!(volume.duplicate_layer(0).is_some())),
        ("take_layers", |volume| drop(volume.take_layers(&[1]))),
        ("arrange_layers", |volume| {
            let layers = volume.layers();
            let (metas, active) = (layers.metas(), layers.active_id());
            volume.arrange_layers(metas, active);
        }),
        ("put_layers_back", |volume| {
            let taken = two_layers().take_layers(&[1]);
            volume.put_layers_back(taken);
        }),
        ("set_active_layer", |volume| volume.set_active_layer(0)),
        ("set_layer_meta", |volume| {
            let meta = volume.layers().metas()[0].clone();
            volume.set_layer_meta(0, LayerMeta { visible: false, ..meta });
        }),
        ("delete_layer", |volume| volume.delete_layer(0)),
        ("reorder_layer", |volume| volume.reorder_layer(0, 1)),
        ("merge_layer_down", |volume| assert!(volume.merge_layer_down(1).is_ok())),
        ("flatten_layers", |volume| assert!(volume.flatten_layers().is_ok())),
    ];
    for (name, door) in doors {
        let mut volume = two_layers();
        volume.begin_stroke();
        coat(&mut volume, [0, 200, 0, 255]);
        let refused = catch_unwind(AssertUnwindSafe(|| door(&mut volume))).is_err();
        assert!(refused, "{name} changed the layers under an open stroke");
        assert_eq!(at(&volume, ON), vec![RED, [0, 200, 0, 255]], "{name} changed them first");
        drop(volume.end_stroke());
        door(&mut volume);
    }
}

/// A stroke that reaches every layer, as a Move does, undoes on every
/// layer, even with another made active between.
#[test]
fn a_stroke_on_every_layer_undoes_on_every_layer() {
    let mut volume = two_layers();
    volume.begin_stroke();
    volume.edit_each_layer(|volume, _| coat(volume, BARE));
    let edit = volume.end_stroke().expect("a stroke");
    assert_eq!(at(&volume, ON), vec![BARE, BARE]);
    volume.set_active_layer(0);
    volume.apply_edit(edit);
    assert_eq!(at(&volume, ON), vec![RED, BLUE]);
}

/// What is seen is the stack put together, voxel by voxel, once the
/// dirty bricks are taken.
#[test]
fn what_is_seen_is_the_stack_put_together() {
    let mut volume = two_layers();
    drained(&mut volume);
    let metas = volume.layers().metas();
    let shown = volume.display_paint().at(ON);
    // The crease the composite read there: the rolling ball's.
    let flat = composite_voxel(
        [(&metas[0], RED), (&metas[1], BLUE)].into_iter(),
        volume.crease_at(ON),
        CLAY,
    );
    assert_eq!(shown, flat);
    assert_ne!(shown, RED, "the wash did nothing");

    // Hiding the wash shows the red under it.
    let mut meta = metas[1].clone();
    meta.visible = false;
    volume.set_layer_meta(1, meta);
    drained(&mut volume);
    assert_eq!(volume.display_paint().at(ON), RED);
}

/// What a brick of the stack is put together from, changed one way.
#[derive(Debug, Clone, Copy)]
enum Touch {
    /// The shape pushed in or out.
    Push(f32),
    /// The paint of the layer at a place in the stack, or none of it.
    Paint(usize, Rgba),
    Mask,
    /// The stroke ended, and another begun.
    EndStroke,
    /// The stroke ended and undone.
    Undo,
}

fn touch() -> impl Strategy<Value = Touch> {
    let rgba = prop_oneof![Just(BARE), Just(RED), Just(BLUE), Just([90, 200, 40, 60])];
    prop_oneof![
        4 => (-1.5f32..1.5).prop_map(Touch::Push),
        3 => (0usize..4, rgba).prop_map(|(layer, rgba)| Touch::Paint(layer, rgba)),
        1 => Just(Touch::Mask),
        1 => Just(Touch::EndStroke),
        1 => Just(Touch::Undo),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    /// What is put together again at each change is all that the change makes
    /// other than it was (issue 238): the colour and the finish of the whole
    /// body are, after each, what the stack put together from nothing is.
    /// With a stroke open, whose film reads the shape as it was before it,
    /// and with it ended or undone.
    #[test]
    fn a_change_puts_together_again_all_that_it_changes(
        touches in prop::collection::vec(
            (touch(), prop::array::uniform3(-15i32..15), 0i32..5),
            1..8,
        ),
    ) {
        // Round the corner where eight bricks meet.
        let mut volume = ball();
        coat(&mut volume, RED);
        for (name, blend) in
            [("Wash", Blend::Wash), ("Gold", Blend::Normal), ("Varnish", Blend::Varnish)]
        {
            volume.add_layer(name, blend).expect("room");
            volume.edit_paint(IVec3::splat(-20), IVec3::new(20, 20, 2), |at, _, _, _| {
                if blend == Blend::Wash || at.x > 3 { BLUE } else { BARE }
            });
        }
        let gold = volume.layers().metas()[2].clone();
        volume.set_layer_meta(2, LayerMeta { metal: true, ..gold });
        drained(&mut volume);
        volume.begin_stroke();
        for (touch, at, reach) in touches {
            let at = IVec3::from_array(at);
            let (lo, hi) = (at - IVec3::splat(reach), at + IVec3::splat(reach));
            match touch {
                Touch::Push(by) => volume.edit_box(lo.as_vec3(), hi.as_vec3(), |_, was| was + by),
                Touch::Paint(layer, rgba) => volume.edit_each_layer(|volume, index| {
                    if index == layer {
                        volume.edit_paint(lo, hi, |_, _, _, _| rgba);
                    }
                }),
                Touch::Mask => volume.edit_mask(lo, hi, |_, _, _| crate::PROTECTED),
                Touch::EndStroke | Touch::Undo => {
                    if let (Some(edit), Touch::Undo) = (volume.end_stroke(), touch) {
                        drop(volume.apply_edit(edit));
                    }
                    volume.begin_stroke();
                }
            }
            drained(&mut volume);
            let seen = |volume: &Volume| {
                (volume.layers().composite().bricks().clone(), volume.layers().finish().bricks().clone())
            };
            let kept = seen(&volume);
            volume.restack();
            drained(&mut volume);
            let afresh = seen(&volume);
            prop_assert!(kept.0 == afresh.0, "the colour after {:?} at {}", touch, at);
            prop_assert!(kept.1 == afresh.1, "the finish after {:?} at {}", touch, at);
        }
    }
}

/// A body moved, turned or rebuilt carries every layer, each where the
/// surface took it.
#[test]
fn a_moved_body_carries_every_layer() {
    let volume = two_layers();
    let shifted = volume.shifted(IVec3::new(32, 0, 0));
    assert_eq!(shifted.layers().metas(), volume.layers().metas());
    assert_eq!(at(&shifted, ON + IVec3::new(32, 0, 0)), vec![RED, BLUE]);
    assert_eq!(shifted.layers().active(), volume.layers().active());
}

/// Both halves of a split keep every layer of their own half.
#[test]
fn both_halves_of_a_split_keep_every_layer() {
    let mut volume = two_layers();
    let (lo, hi) = (IVec3::splat(-20), IVec3::splat(20));
    volume.edit_mask(lo, hi, |_, at, _| if at.x > 0.0 { crate::PROTECTED } else { 0 });
    let mut doc = Document::from_volume(volume);
    let id = doc.active();
    let outcome = doc.split_masked(id).expect("a half masked ball divides");
    for (part, cell) in [(outcome.bodies[0], ON), (outcome.bodies[1], -ON)] {
        let part = doc.volume(part).expect("a part");
        assert_eq!(part.layers().len(), 2, "a part lost a layer");
        assert_eq!(at(part, cell), vec![RED, BLUE], "a part lost its paint at {cell}");
    }
}

/// A change to the stack goes on the history whole, and comes off it.
#[test]
fn a_change_to_the_stack_undoes() {
    let mut doc = Document::from_volume(two_layers());
    let body = doc.active();
    let before = doc.volume(body).expect("a body").layer_state();
    let mut history = History::new(1 << 30);
    doc.volume_mut(body).expect("a body").flatten_layers().expect("room");
    assert_eq!(doc.volume(body).expect("a body").layers().len(), 1);
    history.push(Entry::new(vec![Change::Layers { body, state: Box::new(before.clone()) }]));
    history.undo(&mut doc, &[true]);
    let volume = doc.volume(body).expect("a body");
    assert_eq!(volume.layers().metas(), before.metas);
    assert_eq!(at(volume, ON), vec![RED, BLUE]);
    history.redo(&mut doc, &[true]);
    assert_eq!(doc.volume(body).expect("a body").layers().len(), 1);
}

/// A stack saved and opened is the stack, and its paint is written once,
/// in the layers' section, and not again in the paint section.
#[test]
fn a_stack_is_saved_with_the_document() {
    use crate::project::{ProjectState, Section, read, write};
    let mut volume = two_layers();
    drained(&mut volume);
    let mut doc = Document::from_volume(volume);
    let mut bytes = Vec::new();
    write(&mut bytes, &doc, &ProjectState::default()).expect("writing to memory");
    let (back, _) = read(&mut &bytes[..]).expect("a file just written");
    let body = back.volume(back.active()).expect("the body");
    assert_eq!(body.layers().metas(), doc.volume(doc.active()).expect("a body").layers().metas());
    assert_eq!(at(body, ON), vec![RED, BLUE]);

    let has = |bytes: &[u8], section: Section| bytes.windows(8).any(|w| w == section.tag());
    assert!(has(&bytes, Section::Layers), "a stack with no layers section");
    assert!(!has(&bytes, Section::Paint), "a stack's paint written twice");

    // And a document flattened back to one plain layer writes no section.
    doc.volume_mut(doc.active()).expect("a body").flatten_layers().expect("room");
    let mut plain = Vec::new();
    write(&mut plain, &doc, &ProjectState::default()).expect("writing to memory");
    assert!(!has(&plain, Section::Layers));
    assert!(has(&plain, Section::Paint), "the flattened paint was not written");
}

/// The layer of a body that was never given one, with each of its fields in
/// turn made something else, and the field's name.
///
/// Every field is taken apart by name, with no `..`, so that a field added to
/// [`LayerMeta`] does not build until it is one of these.
fn each_field_changed() -> Vec<(&'static str, LayerMeta)> {
    let first = ball().layers().metas().remove(0);
    let LayerMeta { id, name, blend, opacity, visible, locked, metal, chrome, decal } =
        first.clone();
    assert_ne!(blend, Blend::Wash);
    vec![
        ("id", LayerMeta { id: id + 1, ..first.clone() }),
        ("name", LayerMeta { name: format!("{name} of mine"), ..first.clone() }),
        ("blend", LayerMeta { blend: Blend::Wash, ..first.clone() }),
        ("opacity", LayerMeta { opacity: opacity / 2.0, ..first.clone() }),
        ("visible", LayerMeta { visible: !visible, ..first.clone() }),
        ("locked", LayerMeta { locked: !locked, ..first.clone() }),
        ("metal", LayerMeta { metal: !metal, ..first.clone() }),
        // Chrome is a kind of metal, and means nothing without it.
        ("chrome", LayerMeta { metal: true, chrome: !chrome, ..first.clone() }),
        ("decal", LayerMeta { decal: !decal, ..first }),
    ]
}

/// Whatever is changed of a body's only layer comes back by every road that
/// puts a stack together: a setting undone and redone, a whole stack put
/// back, the layers over it taken off, and a file (issue 708).
#[test]
fn a_bodys_only_layer_keeps_each_of_its_fields() {
    use crate::project::{ProjectState, Section, read, write};
    let has = |bytes: &[u8], section: Section| bytes.windows(8).any(|w| w == section.tag());
    let mut lost = Vec::new();
    for (field, meta) in each_field_changed() {
        let painted = || {
            let mut volume = ball();
            coat(&mut volume, RED);
            volume
        };
        let mut keeps = |road: &str, volume: &Volume| {
            if volume.layers().metas() != [meta.clone()] {
                lost.push(format!("{field}, {road}"));
            }
            assert_eq!(at(volume, ON), vec![RED], "{field}, {road}: the paint");
        };

        let mut whole = painted();
        let mut state = whole.layer_state();
        state.metas = vec![meta.clone()];
        let before = whole.restore_layers(state);
        keeps("put back whole", &whole);

        let mut doc = Document::from_volume(whole);
        let body = doc.active();
        let mut history = History::new(1 << 30);
        history.push(Entry::new(vec![Change::Layers { body, state: Box::new(before) }]));
        history.undo(&mut doc, &[true]);
        history.redo(&mut doc, &[true]);
        keeps("a stack redone", doc.volume(body).expect("a body"));

        // A setting is a change of the same layer, so its id is the one it had.
        if field != "id" {
            let mut doc = Document::from_volume(painted());
            let body = doc.active();
            let volume = doc.volume_mut(body).expect("a body");
            let (metas, active) = (volume.layers().metas(), volume.layers().active_id());
            volume.set_layer_meta(0, meta.clone());
            let mut history = History::new(1 << 30);
            history.push(Entry::new(vec![Change::LayerSettings { body, metas, active }]));
            history.undo(&mut doc, &[true]);
            history.redo(&mut doc, &[true]);
            keeps("a setting redone", doc.volume(body).expect("a body"));
        }

        let mut bytes = Vec::new();
        write(&mut bytes, &doc, &ProjectState::default()).expect("writing to memory");
        // Its paint is in the one section and not in the other as well.
        let written = (has(&bytes, Section::Layers), has(&bytes, Section::Paint));
        assert_eq!(written, (true, false), "{field}: written with the layers, and as paint");
        let (back, _) = read(&mut &bytes[..]).expect("a file just written");
        keeps("saved and opened", back.volume(back.active()).expect("the body"));

        let under = doc.volume_mut(body).expect("a body");
        let over = under.add_layer("Over", Blend::Normal).expect("room");
        let _ = under.take_layers(&[over]);
        keeps("a layer over it taken off", under);
    }
    assert!(lost.is_empty(), "lost: {lost:#?}");
}

/// One change to a stack.
#[derive(Debug, Clone)]
enum Step {
    Add(u8),
    Duplicate(usize),
    Delete(usize),
    Reorder(usize, usize),
    MergeDown(usize),
    Activate(usize),
    Opacity(usize, u8),
    Paint(u8),
    Flatten,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        (0u8..6).prop_map(Step::Add),
        (0usize..20).prop_map(Step::Duplicate),
        (0usize..20).prop_map(Step::Delete),
        (0usize..20, 0usize..20).prop_map(|(a, b)| Step::Reorder(a, b)),
        (0usize..20).prop_map(Step::MergeDown),
        (0usize..20).prop_map(Step::Activate),
        (0usize..20, any::<u8>()).prop_map(|(a, o)| Step::Opacity(a, o)),
        any::<u8>().prop_map(Step::Paint),
        Just(Step::Flatten),
    ]
}

fn same(one: &PaintField, other: &PaintField) -> bool {
    let mut a: Vec<_> = one.bricks().keys().copied().collect();
    let mut b: Vec<_> = other.bricks().keys().copied().collect();
    a.sort_unstable();
    b.sort_unstable();
    a == b && a.iter().all(|coord| one.bricks()[coord] == other.bricks()[coord])
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    /// Whatever is done to a stack, it stays a stack: at least one layer,
    /// at most the cap, the active one in it, the ids each once, and the
    /// whole of it undone by putting back what it was before each change.
    #[test]
    fn any_changes_to_a_stack_undo_back_to_it(steps in proptest::collection::vec(step(), 1..12)) {
        let mut volume = ball();
        coat(&mut volume, RED);
        let mut states = Vec::new();
        for step in steps {
            let before = volume.layer_state();
            let len = volume.layers().len();
            match step {
                Step::Add(blend) => {
                    let _ = volume.add_layer("Layer", Blend::ALL[blend as usize % Blend::ALL.len()]);
                }
                Step::Duplicate(at) => {
                    let _ = volume.duplicate_layer(at % len);
                }
                Step::Delete(at) => volume.delete_layer(at % len),
                Step::Reorder(from, to) => volume.reorder_layer(from % len, to % len),
                Step::MergeDown(at) => drop(volume.merge_layer_down(at % len)),
                Step::Activate(at) => volume.set_active_layer(at % len),
                Step::Opacity(at, opacity) => {
                    let meta = volume.layers().metas()[at % len].clone();
                    volume.set_layer_meta(at % len, LayerMeta { opacity: f32::from(opacity) / 255.0, ..meta });
                }
                Step::Paint(value) => coat(&mut volume, [value, 255 - value, 9, value.max(1)]),
                Step::Flatten => drop(volume.flatten_layers()),
            }
            let layers = volume.layers();
            prop_assert!((1..=super::layers::MAX_LAYERS).contains(&layers.len()));
            prop_assert!(layers.active() < layers.len());
            let mut ids: Vec<_> = layers.metas().iter().map(|meta| meta.id).collect();
            ids.sort_unstable();
            ids.dedup();
            prop_assert_eq!(ids.len(), layers.len(), "an id is on two layers");
            prop_assert_eq!(volume.layer_fields().len(), layers.len());
            states.push(before);
        }
        let first = states.first().cloned().expect("a step");
        for state in states.into_iter().rev() {
            volume.restore_layers(state);
        }
        prop_assert_eq!(volume.layers().metas(), first.metas.clone());
        prop_assert_eq!(volume.layers().active(), first.active);
        for (field, was) in volume.layer_fields().iter().zip(&first.fields) {
            prop_assert!(same(field, was), "a layer's paint did not come back");
        }
    }
}

/// The cells the surface passes through, near the ball's equator.
fn shell(volume: &Volume) -> Vec<IVec3> {
    let mut cells = Vec::new();
    for z in -2..=2 {
        for y in -14..=14 {
            for x in -14..=14 {
                let cell = IVec3::new(x, y, z);
                if volume.sample_voxel(cell).abs() < 0.5 {
                    cells.push(cell);
                }
            }
        }
    }
    cells
}

/// A blend that does not read the shape, so a flatten keeps it exactly. A
/// glaze pools since 2026-11-27, as a wash and a contrast do, and is not one.
fn flat_blend() -> impl Strategy<Value = Blend> {
    prop_oneof![Just(Blend::Normal), Just(Blend::Multiply), Just(Blend::Screen)]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 16, ..ProptestConfig::default() })]

    /// A stack flattened is what was seen, where no blend reads the shape;
    /// and a layer moved up and back down leaves what is seen as it was.
    #[test]
    fn a_flattened_stack_is_what_was_seen(
        layers in proptest::collection::vec(
            (flat_blend(), 0u8..=255, (any::<u8>(), any::<u8>(), any::<u8>(), 1u8..=255)),
            1..5,
        ),
    ) {
        let mut volume = ball();
        for (index, (blend, opacity, (r, g, b, a))) in layers.iter().enumerate() {
            if index > 0 {
                volume.add_layer("Layer", *blend).expect("room");
            }
            let meta = volume.layers().metas()[index].clone();
            volume.set_layer_meta(
                index,
                LayerMeta { blend: *blend, opacity: f32::from(*opacity) / 255.0, ..meta },
            );
            coat(&mut volume, [*r, *g, *b, *a]);
        }
        drained(&mut volume);
        let cells = shell(&volume);
        let seen: Vec<Rgba> = cells.iter().map(|cell| volume.display_paint().at(*cell)).collect();

        if volume.layers().len() > 1 {
            volume.reorder_layer(0, 1);
            volume.reorder_layer(1, 0);
            drained(&mut volume);
            let again: Vec<Rgba> =
                cells.iter().map(|cell| volume.display_paint().at(*cell)).collect();
            prop_assert_eq!(&again, &seen, "up and back down changed what is seen");
        }

        volume.flatten_layers().expect("room");
        drained(&mut volume);
        prop_assert!(volume.layers().is_plain());
        let flat: Vec<Rgba> = cells.iter().map(|cell| volume.display_paint().at(*cell)).collect();
        prop_assert_eq!(flat, seen, "a flatten changed what is seen");
    }
}

/// Layers taken out come back where they were, with their paint, and the
/// stack between is the stack before they were added.
#[test]
fn layers_taken_out_come_back_as_they_were() {
    let mut volume = two_layers();
    volume.set_active_layer(0);
    let before = volume.layer_state();
    let first = volume.add_layer("Coat", Blend::Multiply).expect("room");
    coat(&mut volume, [9, 90, 9, 200]);
    let at = volume.layers().active();
    volume.reorder_layer(at, 0);
    let second = volume.add_layer("Glaze", Blend::Glaze).expect("room");
    coat(&mut volume, [90, 9, 9, 100]);
    let after = volume.layer_state();

    let taken = volume.take_layers(&[first, second]);
    assert_eq!(volume.layers().metas(), before.metas);
    assert_eq!(at_all(&volume), vec![RED, BLUE]);
    volume.put_layers_back(taken);
    assert_eq!(volume.layers().metas(), after.metas);
    assert_eq!(volume.layers().active(), after.active);
    for (field, was) in volume.layer_fields().iter().zip(&after.fields) {
        assert!(same(field, was), "a layer's paint did not come back");
    }

    // Taking every real layer leaves the implicit one.
    let mut fresh = ball();
    let only = fresh.add_layer("Only", Blend::Normal).expect("room");
    let _ = fresh.take_layers(&[only]);
    assert!(fresh.layers().is_plain());
    assert_eq!(fresh.layers().len(), 1);
}

fn at_all(volume: &Volume) -> Vec<Rgba> {
    at(volume, ON)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 32, ..ProptestConfig::default() })]

    /// Any order and any settings, arranged and arranged back, are the
    /// stack as it was, paint and all.
    #[test]
    fn layers_arranged_and_back_are_as_they_were(
        order in Just(vec![0usize, 1, 2, 3]).prop_shuffle(),
        opacity in 0.0f32..1.0,
        active in 0usize..4,
    ) {
        let mut volume = two_layers();
        volume.add_layer("Third", Blend::Screen).expect("room");
        coat(&mut volume, [1, 2, 3, 40]);
        volume.add_layer("Fourth", Blend::Glaze).expect("room");
        let before = volume.layer_state();
        let metas = volume.layers().metas();
        let wanted: Vec<LayerMeta> = order
            .iter()
            .map(|at| LayerMeta { opacity, ..metas[*at].clone() })
            .collect();
        let (had, had_active) = volume.arrange_layers(wanted.clone(), metas[active].id);
        prop_assert_eq!(volume.layers().metas(), wanted);
        prop_assert_eq!(volume.layers().active_id(), metas[active].id);
        volume.arrange_layers(had, had_active);
        prop_assert_eq!(volume.layers().metas(), before.metas.clone());
        prop_assert_eq!(volume.layers().active(), before.active);
        for (field, was) in volume.layer_fields().iter().zip(&before.fields) {
            prop_assert!(same(field, was), "a layer's paint moved");
        }
    }
}

/// A metal layer's paint is metal where it is on top, and as much of it as
/// what is over it leaves: a plain coat over it covers the metal by its
/// coverage, a whole one entirely, and a varnish over that gives its own
/// clear coat. The flag goes through the file.
#[test]
fn a_metal_layer_is_metallic_where_it_is_on_top() {
    use crate::paint::Finish;
    use crate::paint::finish::FinishAmounts;
    let mut volume = ball();
    coat(&mut volume, RED);
    volume.add_layer("Gold", Blend::Normal).expect("room");
    let meta = volume.layers().metas()[1].clone();
    volume.set_layer_meta(1, LayerMeta { metal: true, ..meta });
    coat(&mut volume, [200, 160, 40, 255]);
    drained(&mut volume);
    assert_eq!(volume.finish_at(ON), FinishAmounts::pure(Finish::Metallic));

    volume.add_layer("Over", Blend::Normal).expect("room");
    coat(&mut volume, [20, 40, 210, 100]);
    drained(&mut volume);
    let under = volume.finish_at(ON);
    let left = 1.0 - 100.0 / 255.0;
    assert!((under.metal - left).abs() <= 1.0 / 255.0, "under part of a coat: {under:?}");
    assert_eq!(under.flake, under.metal, "a coat over it took more flake than metal");
    coat(&mut volume, [20, 40, 210, 255]);
    drained(&mut volume);
    assert!(volume.finish_at(ON).is_none(), "a full coat over the metal left it metallic");

    volume.add_layer("Varnish", Blend::Varnish).expect("room");
    coat(&mut volume, [Finish::Gloss.code(), 0, 0, 255]);
    drained(&mut volume);
    assert_eq!(volume.finish_at(ON).to_bytes(), FinishAmounts::pure(Finish::Gloss).to_bytes());

    let bytes = super::layer_file::encode(&[Some(volume.layer_state())]).expect("a section");
    let mut rest = &bytes[..];
    let mut piece = crate::io::project::piece::Piece::new(&mut rest, bytes.len() as u64, true);
    let mut charge = crate::io::project::charge::Charge::document();
    let back = super::layer_file::decode(&mut piece, 1, &mut charge).expect("it reads");
    assert!(back[0].as_ref().expect("a stack").metas[1].metal, "the metal flag was lost");
}

/// A metal feathered into paint reaches the mesh as a ramp: some vertices
/// are part metal, and no triangle's corners differ by much more than the
/// ramp climbs across one. Until 2026-11-28 a vertex took its voxel's code,
/// and every triangle on the line where the coverage passed half a coat
/// had one corner metal and another not.
#[test]
fn a_feathered_metal_reaches_the_mesh_as_a_ramp() {
    use crate::mesh::{BrickMesh, MeshScratch};
    // Over eight voxels, by a smooth step whose steepest is half as steep
    // again as the straight line.
    let width = 8.0;
    let mut volume = ball();
    coat(&mut volume, RED);
    volume.add_layer("Gold", Blend::Normal).expect("room");
    let meta = volume.layers().metas()[1].clone();
    volume.set_layer_meta(1, LayerMeta { metal: true, ..meta });
    volume.edit_paint(IVec3::splat(-20), IVec3::splat(20), |_, at, _, _| {
        let t = (at.dot(Vec3::new(1.0, 0.4, 0.2).normalize()) / width + 0.5).clamp(0.0, 1.0);
        [200, 160, 40, (t * t * (3.0 - 2.0 * t) * 255.0).round() as u8]
    });
    drained(&mut volume);
    let (mut scratch, mut mesh) = (MeshScratch::default(), BrickMesh::default());
    let (mut part, mut worst, mut triangles) = (0, 0.0f32, 0);
    for coord in volume.brick_coords() {
        volume.mesh_brick(coord, &mut scratch, &mut mesh);
        if mesh.vertices.is_empty() {
            continue;
        }
        assert_eq!(mesh.finish.len(), mesh.vertices.len(), "a finish for each vertex");
        let metal = |at: u32| f32::from(mesh.finish[at as usize][0]) / 255.0;
        part +=
            (0..mesh.vertices.len() as u32).filter(|at| (0.1..0.9).contains(&metal(*at))).count();
        for triangle in mesh.indices.as_chunks::<3>().0 {
            let corners = triangle.map(metal);
            let most = corners.iter().copied().fold(0.0, f32::max);
            let least = corners.iter().copied().fold(1.0, f32::min);
            worst = worst.max(most - least);
            triangles += 1;
        }
    }
    // A triangle is at most a cell's diagonal across, the square root of
    // three voxels, over which the smooth step climbs at most 1.5 / width
    // a voxel.
    let most = 3f32.sqrt() * 1.5 / width;
    assert!(triangles > 1000, "only {triangles} triangles");
    assert!(part > 50, "only {part} vertices are part metal");
    assert!(worst <= most + 2.0 / 255.0, "a triangle's corners differ by {worst} of metal");
}

/// What putting the whole stack together costs on a ball, by what is in
/// the stack: every brick with paint in it put together again, as a
/// change to the stack does (a stamp does so for the voxels it changed
/// alone). A measurement, run by hand in release: `cargo test --release
/// -p hani-core -- --ignored what_putting_the_layers_together_costs
/// --nocapture`.
#[test]
#[ignore = "a measurement, not a claim: run by hand, in release"]
fn what_putting_the_layers_together_costs() {
    use crate::paint::Finish;
    // Each layer over the red: its blend, whether it is metal, its paint.
    type Stack<'a> = &'a [(Blend, bool, Rgba)];
    let stacks: [(&str, Stack); 4] = [
        ("paint, half a coat over it", &[(Blend::Normal, false, [20, 40, 210, 128])]),
        (
            "and a gloss varnish over all",
            &[(Blend::Normal, false, [20, 40, 210, 128]), (Blend::Varnish, false, [3, 0, 0, 255])],
        ),
        (
            "a metal, half a coat of glaze over it",
            &[
                (Blend::Normal, true, [200, 160, 40, 255]),
                (Blend::Glaze, false, [20, 40, 210, 128]),
            ],
        ),
        (
            "and a gloss varnish over all",
            &[
                (Blend::Normal, true, [200, 160, 40, 255]),
                (Blend::Glaze, false, [20, 40, 210, 128]),
                (Blend::Varnish, false, [3, 0, 0, 255]),
            ],
        ),
    ];
    assert_eq!(Finish::Gloss.code(), 3);
    for (name, layers) in stacks {
        let mut volume = Volume::new(0.25);
        volume.seed_sphere(Vec3::ZERO, 12.0);
        let paint = |volume: &mut Volume, rgba: Rgba| {
            volume.edit_paint(IVec3::splat(-60), IVec3::splat(60), |_, _, _, _| rgba);
        };
        paint(&mut volume, RED);
        for (index, (blend, metal, rgba)) in layers.iter().enumerate() {
            volume.add_layer("Layer", *blend).expect("room");
            let meta = volume.layers().metas()[index + 1].clone();
            volume.set_layer_meta(index + 1, LayerMeta { metal: *metal, ..meta });
            paint(&mut volume, *rgba);
        }
        drained(&mut volume);
        let mut times = Vec::new();
        for _ in 0..15 {
            volume.restack();
            let started = web_time::Instant::now();
            drained(&mut volume);
            times.push(started.elapsed().as_secs_f64() * 1000.0);
        }
        times.sort_by(f64::total_cmp);
        // And meshing every brick, which reads the paint and the finish at
        // each vertex.
        let (mut scratch, mut mesh) =
            (crate::mesh::MeshScratch::default(), crate::mesh::BrickMesh::default());
        let coords: Vec<_> = volume.brick_coords().collect();
        let mut meshing = Vec::new();
        for _ in 0..7 {
            let started = web_time::Instant::now();
            for coord in &coords {
                volume.mesh_brick(*coord, &mut scratch, &mut mesh);
            }
            meshing.push(started.elapsed().as_secs_f64() * 1000.0);
        }
        meshing.sort_by(f64::total_cmp);
        eprintln!(
            "{name}: median {:.1} ms, least {:.1} ms; meshing median {:.1} ms, least {:.1} ms",
            times[7], times[0], meshing[3], meshing[0]
        );
    }
}

/// A chrome layer is a metal layer whose finish is chrome: where its paint
/// is on top the surface has the chrome finish, and the same layer without
/// the flag is a metallic paint's again.
#[test]
fn a_chrome_layer_is_chrome_where_it_is_on_top() {
    use crate::paint::Finish;
    use crate::paint::finish::FinishAmounts;
    let mut volume = ball();
    volume.add_layer("Mirror", Blend::Normal).expect("room");
    let meta = volume.layers().metas()[1].clone();
    volume.set_layer_meta(1, LayerMeta { metal: true, chrome: true, ..meta.clone() });
    coat(&mut volume, [210, 210, 220, 255]);
    drained(&mut volume);
    assert_eq!(volume.finish_at(ON), FinishAmounts::pure(Finish::Chrome));
    volume.set_layer_meta(1, LayerMeta { metal: true, chrome: false, ..meta.clone() });
    drained(&mut volume);
    assert_eq!(volume.finish_at(ON), FinishAmounts::pure(Finish::Metallic));
    // Chrome means nothing without metal.
    volume.set_layer_meta(1, LayerMeta { metal: false, chrome: true, ..meta });
    drained(&mut volume);
    assert!(volume.finish_at(ON).is_none());
}

/// A contrast over a pale coat, the speedpaint the maintainer showed on
/// bottle toppers: darker in a fold than on a flat, paler on a ridge than
/// on a flat, and the run between them in tones between. The fixture is
/// a slab with a rod half sunk in it (a ridge along its crest, a fold at
/// each foot) and a groove cut beside it.
#[test]
fn a_contrast_is_dark_in_the_fold_pale_on_the_ridge_and_between_on_the_run() {
    let voxel = 0.1;
    let mut volume = Volume::new(voxel);
    // Wide enough that the flat is well clear of the box's end, where the
    // field stops short of a closed surface.
    let (lo, hi) = (Vec3::new(-8.0, -5.0, -4.0), Vec3::new(5.0, 3.0, 4.0));
    volume.edit_box(lo, hi, move |p, _| {
        let rod = Vec3::new(p.x + 1.5, p.y, 0.0).length() - 0.8;
        // A groove half a millimetre wide and 0.6 deep at x = 2.5.
        let cut = ((p.x - 2.5).abs() - 0.25).max(-0.6 - p.y);
        let d = p.y.min(rod).max(-cut);
        (d / voxel).clamp(crate::brick::INSIDE, crate::brick::OUTSIDE)
    });
    let (vlo, vhi) = volume.voxel_bounds(lo, hi);
    volume.edit_paint(vlo, vhi, |_, _, _, _| [235, 230, 220, 255]);
    volume.add_layer("Contrast", Blend::Contrast).expect("room");
    volume.edit_paint(vlo, vhi, |_, _, _, _| [150, 30, 25, 255]);
    drained(&mut volume);
    // The tone of the surface nearest `at`: its paint's lightness.
    let tone = |at: Vec3| {
        let mut point = at;
        for _ in 0..8 {
            point -= volume.gradient_world(point) * volume.sample_world(point) * voxel;
        }
        let rgba = volume.display_paint().at((point / voxel).round().as_ivec3());
        f32::from(rgba[0]) + f32::from(rgba[1]) + f32::from(rgba[2])
    };
    let flat = tone(Vec3::new(-4.5, 0.1, 0.0));
    let ridge = tone(Vec3::new(-1.5, 0.9, 0.0));
    let fold = tone(Vec3::new(-0.6, 0.05, 0.0));
    let groove = tone(Vec3::new(2.5, -0.5, 0.0));
    assert!(fold < flat - 30.0, "the fold {fold} is not darker than the flat {flat}");
    assert!(groove < flat - 30.0, "the groove {groove} is not darker than the flat {flat}");
    assert!(ridge > flat + 30.0, "the ridge {ridge} is not paler than the flat {flat}");
    // Down the rod's flank from its crest to its foot, the tone falls by
    // steps and not at once: more than four tones between.
    let run: Vec<f32> = (0..=12)
        .map(|step| {
            let turn = step as f32 / 12.0 * 1.45;
            tone(Vec3::new(-1.5 + 0.85 * turn.sin(), 0.85 * turn.cos(), 0.0))
        })
        .collect();
    // Four, measured, round two: the flank of a rod more curved than the
    // ball is convex all the way down at the ball's size, and turns where
    // the fillet at its foot begins (the run read 291 on the flank, then
    // 259, 216, 186, 163 and 141 toward the fold).
    let between = run.iter().filter(|t| **t < ridge - 10.0 && **t > fold + 10.0).count();
    assert!(between >= 4, "the run from ridge {ridge} to fold {fold} read {run:?}");
}

/// A layer of any kind a flatten keeps exactly where the surface is flat:
/// a plain blend, metal or not, chrome or not, or a varnish of a finish
/// that is not a metal.
fn any_layer() -> impl Strategy<Value = (Blend, bool, bool, u8, Rgba)> {
    let paint =
        (flat_blend(), any::<bool>(), any::<bool>(), 1u8..=255, any::<[u8; 3]>(), 1u8..=255)
            .prop_map(|(blend, metal, chrome, opacity, [r, g, b], a)| {
                (blend, metal, chrome, opacity, [r, g, b, a])
            });
    let varnish = (1u8..=3, 1u8..=255, 1u8..=255)
        .prop_map(|(code, opacity, a)| (Blend::Varnish, false, false, opacity, [code, 0, 0, a]));
    prop_oneof![3 => paint, 1 => varnish]
}

type Look = (Rgba, crate::paint::finish::FinishAmounts);

/// The colour and the finish at each of `cells`.
fn seen_at(volume: &Volume, cells: &[IVec3]) -> Vec<Look> {
    cells.iter().map(|cell| (volume.display_paint().at(*cell), volume.finish_at(*cell))).collect()
}

/// Whether two looks of a cell are the same to a level or two: the colour
/// to the level, its coverage to one, each amount of the finish to two and
/// a half, and the coat's roughness to five where there is a fifth of a
/// coat or more for it to mean anything. Each amount is a byte, and a
/// flatten shares a voxel's out over up to three layers of bytes.
fn looks_the_same((colour, finish): Look, (was_colour, was): Look) -> bool {
    let near = |a: f32, b: f32, levels: f32| (a - b).abs() <= levels / 255.0;
    colour[..3] == was_colour[..3]
        && colour[3].abs_diff(was_colour[3]) <= 1
        && near(finish.metal, was.metal, 2.5)
        && near(finish.flake, was.flake, 2.5)
        && near(finish.coat, was.coat, 2.5)
        && (was.coat < 0.2 || near(finish.coat_roughness, was.coat_roughness, 5.0))
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 32, ..ProptestConfig::default() })]

    /// Issue 240: "Flatten layers removes most of the metallic effect". A
    /// stack of any plain layers, metal or chrome or neither, and varnishes,
    /// flattened, looks as it did at every cell of the surface: its colour,
    /// and its metal, its flakes and its varnish. A stack with no metal
    /// flattens to no metal layer. And it is charged no more than the stack
    /// was, which is why the application asks the memory ceiling nothing of
    /// a flatten (issue 557).
    #[test]
    fn flattening_keeps_what_is_seen(layers in proptest::collection::vec(any_layer(), 1..6)) {
        let mut volume = ball();
        for (index, (blend, metal, chrome, opacity, rgba)) in layers.iter().enumerate() {
            if index > 0 {
                volume.add_layer("Layer", *blend).expect("room");
            }
            let meta = volume.layers().metas()[index].clone();
            volume.set_layer_meta(index, LayerMeta {
                blend: *blend,
                metal: *metal,
                chrome: *chrome,
                opacity: f32::from(*opacity) / 255.0,
                ..meta
            });
            coat(&mut volume, *rgba);
        }
        drained(&mut volume);
        let cells = shell(&volume);
        let before = seen_at(&volume, &cells);
        let charged = |volume: &Volume| crate::project::charged_body(volume).total();
        let was_charged = charged(&volume);

        volume.flatten_layers().expect("room");
        drained(&mut volume);
        prop_assert!(charged(&volume) <= was_charged, "a flatten came to more than the stack");
        let after = seen_at(&volume, &cells);
        for ((now, was), cell) in after.into_iter().zip(before).zip(&cells) {
            prop_assert!(looks_the_same(now, was), "at {:?}: {:?} was {:?}", cell, now, was);
        }
        let metas = volume.layers().metas();
        prop_assert!(metas.len() <= super::layers::MAX_LAYERS);
        let metal = layers.iter().any(|(blend, metal, _, _, _)| *metal && *blend != Blend::Varnish);
        if !metal {
            prop_assert!(metas.iter().all(|meta| !meta.metal), "{:?}", metas);
        }
    }
}

/// The maintainer's horn: gold metallic paint over a red base, a shade
/// multiplied over the gold, and a gloss varnish over all of it.
/// Flattened, it is the paint, its metal on a metal layer, and the varnish
/// as it was, and every cell looks as it did; until issue 240 the gold was
/// plain paint after a flatten, its finish only the varnish's.
#[test]
fn a_flattened_metallic_stays_metallic() {
    use crate::paint::Finish;
    let mut volume = ball();
    coat(&mut volume, RED);
    volume.add_layer("Gold", Blend::Normal).expect("room");
    let meta = volume.layers().metas()[1].clone();
    volume.set_layer_meta(1, LayerMeta { metal: true, ..meta });
    coat(&mut volume, [200, 160, 40, 230]);
    volume.add_layer("Shade", Blend::Multiply).expect("room");
    coat(&mut volume, [150, 120, 90, 120]);
    volume.add_layer("Varnish: Gloss", Blend::Varnish).expect("room");
    coat(&mut volume, [Finish::Gloss.code(), 0, 0, 255]);
    drained(&mut volume);
    let cells = shell(&volume);
    let before = seen_at(&volume, &cells);
    assert!(before.iter().all(|(_, finish)| finish.metal > 0.85), "the fixture is not metal");

    volume.flatten_layers().expect("room");
    drained(&mut volume);
    let metas = volume.layers().metas();
    let names: Vec<&str> = metas.iter().map(|meta| meta.name.as_str()).collect();
    assert_eq!(names, ["Paint", "Metal", "Varnish: Gloss"]);
    assert!(metas[1].metal && !metas[1].chrome);
    assert_eq!(metas[2].blend, Blend::Varnish);
    for ((now, was), cell) in seen_at(&volume, &cells).into_iter().zip(before).zip(&cells) {
        assert!(looks_the_same(now, was), "at {cell}: {now:?} was {was:?}");
    }
}

/// A varnish with paint laid over it after: the paint covers the coat
/// where it lies, which the varnish kept as it was over a flattened stack
/// would not, so the coat is put together again on two varnish layers.
/// Chrome half over a metallic keeps both, on a metal layer and a chrome
/// one.
#[test]
fn a_varnish_painted_over_and_chrome_over_a_metallic_flatten_as_they_were() {
    use crate::paint::Finish;
    let mut volume = ball();
    coat(&mut volume, RED);
    let metal = |volume: &mut Volume, chrome: bool| {
        let at = volume.layers().active();
        let meta = volume.layers().metas()[at].clone();
        volume.set_layer_meta(at, LayerMeta { metal: true, chrome, ..meta });
    };
    volume.add_layer("Silver", Blend::Normal).expect("room");
    metal(&mut volume, false);
    coat(&mut volume, [200, 200, 205, 255]);
    volume.add_layer("Chrome", Blend::Normal).expect("room");
    metal(&mut volume, true);
    coat(&mut volume, [200, 200, 205, 128]);
    volume.add_layer("Matte", Blend::Varnish).expect("room");
    coat(&mut volume, [Finish::Matte.code(), 0, 0, 255]);
    volume.add_layer("Gloss", Blend::Varnish).expect("room");
    coat(&mut volume, [Finish::Gloss.code(), 0, 0, 150]);
    volume.add_layer("Over", Blend::Normal).expect("room");
    coat(&mut volume, BLUE);
    drained(&mut volume);
    let cells = shell(&volume);
    let before = seen_at(&volume, &cells);

    volume.flatten_layers().expect("room");
    drained(&mut volume);
    let metas = volume.layers().metas();
    let names: Vec<&str> = metas.iter().map(|meta| meta.name.as_str()).collect();
    assert_eq!(names, ["Paint", "Metal", "Chrome", "Varnish", "Varnish 2"]);
    for ((now, was), cell) in seen_at(&volume, &cells).into_iter().zip(before).zip(&cells) {
        assert!(looks_the_same(now, was), "at {cell}: {now:?} was {was:?}");
    }

    // Found in review: merging the flatten's layers down lost the metal,
    // the Metal onto the Paint going plain and the Chrome onto the Metal
    // turning to flakes. A layer holds one finish: each is refused, and
    // the stack and what is seen stay as they were.
    let flat = volume.layers().metas();
    let seen = seen_at(&volume, &cells);
    for index in [1, 2] {
        let refused = volume.merge_layer_down(index);
        assert_eq!(refused, Err(super::layers::MergeRefused::Finishes), "layer {index}");
        assert_eq!(volume.layers().metas(), flat, "a refused merge changed the stack");
    }
    drained(&mut volume);
    assert_eq!(seen_at(&volume, &cells), seen, "a refused merge changed what is seen");
    assert_eq!(volume.merge_layer_down(4), Err(super::layers::MergeRefused::Varnish));
}

/// A merge down of two layers of one finish is one layer of it; with one
/// of the two empty, the merged layer takes the finish of the one that has
/// paint, metal onto an empty plain layer staying metal.
#[test]
fn a_merge_keeps_the_finish_of_the_paint_it_holds() {
    use crate::paint::Finish;
    use crate::paint::finish::FinishAmounts;
    let mut volume = ball();
    volume.add_layer("Gold", Blend::Normal).expect("room");
    let meta = volume.layers().metas()[1].clone();
    volume.set_layer_meta(1, LayerMeta { metal: true, ..meta });
    coat(&mut volume, [200, 160, 40, 255]);
    // The plain layer under it is empty.
    assert_eq!(volume.merge_layer_down(1), Ok(super::layers::Merged::Whole));
    drained(&mut volume);
    let metas = volume.layers().metas();
    assert_eq!(metas.len(), 1);
    assert!(metas[0].metal, "metal merged onto an empty layer went plain");
    assert_eq!(volume.finish_at(ON), FinishAmounts::pure(Finish::Metallic));
    // Two metal layers of one finish merge.
    volume.add_layer("More gold", Blend::Normal).expect("room");
    let meta = volume.layers().metas()[1].clone();
    volume.set_layer_meta(1, LayerMeta { metal: true, ..meta });
    coat(&mut volume, [210, 170, 50, 128]);
    assert_eq!(volume.merge_layer_down(1), Ok(super::layers::Merged::Whole));
    assert!(volume.layers().metas()[0].metal);
}

/// What a flatten costs, in release, against what main's cost: main's put
/// the colour together (`merge_fields`, what it did) and copied the
/// varnishes; this puts the finish together too and shares it out. On the
/// application's default body (a ball of 30 mm radius at 0.25
/// mm) and on a stand-in for a 30 mm figure at 0.1 mm (a ball 30 mm
/// across), each with four layers: a red coat, a gold metal over it, half a
/// coat of glaze, and a gloss varnish over all. The median of five.
///
/// `cargo test --release -p hani-core what_a_flatten_costs -- --ignored
/// --nocapture`.
#[test]
#[ignore = "a measurement, not a claim: run by hand, in release"]
fn what_a_flatten_costs() {
    use crate::paint::Finish;
    use std::time::Instant;
    for (name, voxel, radius) in [("the default body", 0.25, 30.0), ("a 30 mm figure", 0.1, 15.0)] {
        let mut volume = Volume::new(voxel);
        volume.seed_sphere(Vec3::ZERO, radius);
        let reach = (radius / voxel) as i32 + 8;
        let paint = |volume: &mut Volume, rgba: Rgba| {
            volume.edit_paint(IVec3::splat(-reach), IVec3::splat(reach), |_, _, _, _| rgba);
        };
        paint(&mut volume, RED);
        let layers: [(Blend, bool, Rgba); 3] = [
            (Blend::Normal, true, [200, 160, 40, 255]),
            (Blend::Glaze, false, [20, 40, 210, 128]),
            (Blend::Varnish, false, [Finish::Gloss.code(), 0, 0, 255]),
        ];
        for (index, (blend, metal, rgba)) in layers.iter().enumerate() {
            volume.add_layer("Layer", *blend).expect("room");
            let meta = volume.layers().metas()[index + 1].clone();
            volume.set_layer_meta(index + 1, LayerMeta { metal: *metal, ..meta });
            paint(&mut volume, *rgba);
        }
        drained(&mut volume);
        let bricks = volume.layer_fields()[0].bricks().len();
        let median = |mut times: Vec<f64>| {
            times.sort_by(f64::total_cmp);
            times[times.len() / 2]
        };
        let main: Vec<f64> = (0..5)
            .map(|_| {
                let stack = volume.layer_stack();
                let metas: Vec<LayerMeta> = stack.iter().map(|(meta, _)| meta.clone()).collect();
                let fields: Vec<&PaintField> = stack.iter().map(|(_, field)| *field).collect();
                let start = Instant::now();
                let flat = super::layers::merge_fields(&metas, &fields, CLAY);
                let kept: Vec<PaintField> = metas
                    .iter()
                    .zip(&fields)
                    .filter(|(meta, _)| meta.blend == Blend::Varnish)
                    .map(|(_, field)| (*field).clone())
                    .collect();
                let took = start.elapsed().as_secs_f64() * 1000.0;
                drop((flat, kept));
                took
            })
            .collect();
        let stack = volume.layer_state();
        let now: Vec<f64> = (0..5)
            .map(|_| {
                volume.restore_layers(stack.clone());
                drained(&mut volume);
                let start = Instant::now();
                volume.flatten_layers().expect("room");
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        eprintln!(
            "{name}, {bricks} bricks of paint: main's flatten {:.1} ms, this one {:.1} ms",
            median(main),
            median(now)
        );
    }
}

/// Found in review: a flatten that needed more layers than a body holds
/// left hidden varnishes out without a word. Now it is refused, and the
/// stack is left as it was: a metal under fifteen hidden varnishes would
/// need seventeen, the paint, its metal and the fifteen.
#[test]
fn a_flatten_past_the_limit_is_refused_and_drops_nothing() {
    use crate::paint::Finish;
    let mut volume = ball();
    let meta = volume.layers().metas()[0].clone();
    volume.set_layer_meta(0, LayerMeta { metal: true, ..meta });
    coat(&mut volume, [200, 160, 40, 255]);
    for _ in 0..15 {
        volume.add_layer("Hidden", Blend::Varnish).expect("room");
        coat(&mut volume, [Finish::Matte.code(), 0, 0, 255]);
        let at = volume.layers().active();
        let meta = volume.layers().metas()[at].clone();
        volume.set_layer_meta(at, LayerMeta { visible: false, ..meta });
    }
    assert_eq!(volume.layers().len(), super::layers::MAX_LAYERS);
    let before = volume.layer_state();
    let refused = volume.flatten_layers();
    assert_eq!(refused, Err(super::flatten::TooManyLayers(17)));
    assert_eq!(volume.layers().metas(), before.metas, "a refused flatten changed the stack");
    for (field, was) in volume.layer_fields().iter().zip(&before.fields) {
        assert!(same(field, was), "a refused flatten changed a layer's paint");
    }
}

/// What a merge down of two layers that both hold paint gives, by their
/// finishes and blends, as the help page says it: the merged layer's
/// metal and chrome, or why it is refused. Written out apart from
/// `Layers::merge_down`, which the test holds to it.
fn merge_rule(
    lower: (Blend, bool, bool),
    upper: (Blend, bool, bool),
) -> Result<(bool, bool), super::layers::MergeRefused> {
    use super::layers::MergeRefused;
    let finish = |(_, metal, chrome): (Blend, bool, bool)| (metal, metal && chrome);
    if lower.0 == Blend::Varnish || upper.0 == Blend::Varnish {
        return Err(MergeRefused::Varnish);
    }
    if finish(lower) == finish(upper) {
        return Ok(finish(lower));
    }
    // A plain tint onto a metal or a chrome: the metal through the tint.
    if !upper.1 && upper.0 != Blend::Normal && lower.1 {
        return Ok(finish(lower));
    }
    Err(MergeRefused::Finishes)
}

/// Found in review: the first round's merge refused every pair of finishes
/// that differ, and so refused what main merged rightly, a glaze or a wash
/// over a metal, which is the metal seen through a tint. Over every pair
/// of finish (plain, metal, chrome) and blend, both holding paint where
/// the other does: the merged layer's finish, or the refusal, is the
/// rule's; a refused merge leaves the stack as it was.
#[test]
fn a_merge_down_over_every_pair_of_finish_and_blend_is_the_rules() {
    let finishes = [(false, false), (true, false), (true, true)];
    let mut merged = 0;
    let mut refused = 0;
    for lower_blend in Blend::ALL {
        for upper_blend in Blend::ALL {
            for (lower_metal, lower_chrome) in finishes {
                for (upper_metal, upper_chrome) in finishes {
                    // A varnish layer is never metal.
                    if (lower_blend == Blend::Varnish && lower_metal)
                        || (upper_blend == Blend::Varnish && upper_metal)
                    {
                        continue;
                    }
                    let lower = (lower_blend, lower_metal, lower_chrome);
                    let upper = (upper_blend, upper_metal, upper_chrome);
                    let mut volume = ball();
                    let meta = volume.layers().metas()[0].clone();
                    let set = LayerMeta {
                        blend: lower_blend,
                        metal: lower_metal,
                        chrome: lower_chrome,
                        ..meta
                    };
                    volume.set_layer_meta(0, set);
                    coat(&mut volume, [200, 160, 40, 255]);
                    volume.add_layer("Upper", upper_blend).expect("room");
                    let meta = volume.layers().metas()[1].clone();
                    let set = LayerMeta { metal: upper_metal, chrome: upper_chrome, ..meta };
                    volume.set_layer_meta(1, set);
                    coat(&mut volume, [3, 40, 120, 160]);
                    let before = volume.layers().metas();
                    let got = volume.merge_layer_down(1);
                    match merge_rule(lower, upper) {
                        Ok((metal, chrome)) => {
                            let whole = Ok(super::layers::Merged::Whole);
                            assert_eq!(got, whole, "{lower:?} under {upper:?}");
                            let after = &volume.layers().metas()[0];
                            let finish = (after.metal, after.chrome);
                            assert_eq!(finish, (metal, chrome), "{lower:?} under {upper:?}");
                            merged += 1;
                        }
                        Err(why) => {
                            assert_eq!(got, Err(why), "{lower:?} under {upper:?}");
                            assert_eq!(
                                volume.layers().metas(),
                                before,
                                "a refused merge changed it"
                            );
                            refused += 1;
                        }
                    }
                }
            }
        }
    }
    eprintln!("{merged} pairs merge and {refused} are refused");
    assert!(merged > 0 && refused > 0);
}

/// A tint over a metal merges into it where the metal under it is whole,
/// and what lies past it, or over its feathered edge, stays on the tint's
/// own layer: nothing is lost (found in the third review: a tint one voxel
/// past its metal, at a 255th, was refused, and a real glaze or wash
/// always strays). A layer that is not seen, hidden or at no opacity, is
/// refused if it holds paint, which a merge would throw away, and merges
/// away if it holds none (found in the same review: a metal at no opacity
/// merged and its paint was gone; an empty hidden layer was refused).
#[test]
fn a_tint_past_its_metal_stays_and_an_unseen_layer_with_paint_does_not_merge() {
    use super::layers::{MergeRefused, Merged};
    let metal_under = |tint_from: i32| {
        let mut volume = ball();
        let meta = volume.layers().metas()[0].clone();
        volume.set_layer_meta(0, LayerMeta { metal: true, ..meta });
        let gold = |_, _, _, _| [200, 160, 40, 255];
        volume.edit_paint(IVec3::new(0, -20, -20), IVec3::splat(20), gold);
        volume.add_layer("Glaze", Blend::Glaze).expect("room");
        let blue = |_, _, _, _| [20, 40, 210, 128];
        volume.edit_paint(IVec3::new(tint_from, -20, -20), IVec3::splat(20), blue);
        volume
    };
    let mut within = metal_under(4);
    assert_eq!(within.merge_layer_down(1), Ok(Merged::Whole));
    assert_eq!(within.layers().len(), 1);
    assert!(within.layers().metas()[0].metal);

    // The reviewer's case: one voxel past the metal, at a 255th.
    let mut faint = metal_under(0);
    let strip = |_, _, _, _| [20, 40, 210, 1];
    faint.edit_paint(IVec3::new(-1, -20, -20), IVec3::new(-1, 20, 20), strip);
    assert_eq!(faint.merge_layer_down(1), Ok(Merged::TintKept));
    let fields = faint.layer_fields();
    assert_eq!(fields.len(), 2);
    assert!(faint.layers().metas()[0].metal);
    let kept: Vec<IVec3> =
        shell(&faint).into_iter().filter(|cell| fields[1].at(*cell)[3] != 0).collect();
    assert!(!kept.is_empty() && kept.iter().all(|cell| cell.x == -1), "{kept:?}");

    let mut past = metal_under(-20);
    assert_eq!(past.merge_layer_down(1), Ok(Merged::TintKept));
    let fields = past.layer_fields();
    assert!(shell(&past).iter().all(|cell| fields[1].at(*cell)[3] == 0 || cell.x < 0));

    for unseen in [
        LayerMeta { visible: false, ..LayerMeta::plain(0, "") },
        LayerMeta { opacity: 0.0, ..LayerMeta::plain(0, "") },
    ] {
        let mut volume = metal_under(4);
        let meta = volume.layers().metas()[1].clone();
        let set = LayerMeta { visible: unseen.visible, opacity: unseen.opacity, ..meta };
        volume.set_layer_meta(1, set);
        assert_eq!(volume.merge_layer_down(1), Err(MergeRefused::Unseen));
        assert_eq!(volume.layers().len(), 2, "a layer not seen lost its paint");
        // Not seen and empty: it merges away.
        let mut volume = ball();
        coat(&mut volume, RED);
        volume.add_layer("Empty", Blend::Normal).expect("room");
        let meta = volume.layers().metas()[1].clone();
        let set = LayerMeta { visible: unseen.visible, opacity: unseen.opacity, ..meta };
        volume.set_layer_meta(1, set);
        assert_eq!(volume.merge_layer_down(1), Ok(Merged::Whole));
        assert_eq!(volume.layers().len(), 1);
    }
}

/// Found in the third review: the merge test held the code's branches to
/// themselves, on whole layers, and never asked what a merge is for, that
/// what is seen is what was seen. Over every pair of finish and blend that
/// merges, on layers of uneven coverage, the upper straying past the lower
/// and the lower feathered at its edge: at every cell of the surface the
/// colour is what it was to a level, and its coverage to one; the flakes
/// and the chrome to two and a half levels; and the metal too, but for a
/// tint merged into the metal under it, where the metal is the whole of
/// the finish after and the tint hid a share of it before: it only gains,
/// by at most what the tint hid, 0.102 of the finish here (measured; the
/// reviewer measured a whole contrast taking a metal from 0.88 to 1, a
/// glaze from 0.95). A glaze's, a wash's or a contrast's pooling a merge
/// never kept: their colour moves by at most 3 levels here (measured), and
/// the rest by at most one.
#[test]
fn a_merge_down_keeps_what_is_seen() {
    let finishes = [(false, false), (true, false), (true, true)];
    // Uneven: the lower whole to the left, feathered across the middle and
    // bare to the right; the upper over all of it but the far left, fading
    // from top to bottom.
    let lower_alpha = |cell: IVec3| match cell.x {
        x if x < -2 => 255,
        x if x > 6 => 0,
        x => (255 - (x + 2) * 28) as u8,
    };
    let upper_alpha =
        |cell: IVec3| if cell.x < -10 { 0 } else { (40 + (cell.y + 14) * 7).clamp(1, 255) as u8 };
    let mut most_metal = 0.0f32;
    let mut most_pooled = 0u8;
    let mut pairs = 0;
    // One body for every pair: its relief, which the pooling blends read, is
    // rolled once and paint does not change it. Each pair begins on the one
    // layer left and paints every cell of it anew.
    let mut volume = ball();
    let fresh = volume.layers().metas()[0].clone();
    let cells = shell(&volume);
    for lower_blend in Blend::ALL {
        for upper_blend in Blend::ALL {
            for (lower_metal, lower_chrome) in finishes {
                for (upper_metal, upper_chrome) in finishes {
                    let lower = (lower_blend, lower_metal, lower_chrome);
                    let upper = (upper_blend, upper_metal, upper_chrome);
                    if (lower_blend == Blend::Varnish && lower_metal)
                        || (upper_blend == Blend::Varnish && upper_metal)
                        || merge_rule(lower, upper).is_err()
                    {
                        continue;
                    }
                    // The pair before may have kept its tint's own layer.
                    if volume.layers().len() > 1 {
                        volume.delete_layer(1);
                    }
                    assert_eq!(volume.layers().len(), 1, "a pair begins on one layer");
                    let set = LayerMeta {
                        blend: lower_blend,
                        metal: lower_metal,
                        chrome: lower_chrome,
                        ..fresh.clone()
                    };
                    volume.set_layer_meta(0, set);
                    volume.edit_paint(IVec3::splat(-20), IVec3::splat(20), |cell, _, _, _| {
                        [200, 160, 40, lower_alpha(cell)]
                    });
                    volume.add_layer("Upper", upper_blend).expect("room");
                    let meta = volume.layers().metas()[1].clone();
                    let set = LayerMeta { metal: upper_metal, chrome: upper_chrome, ..meta };
                    volume.set_layer_meta(1, set);
                    volume.edit_paint(IVec3::splat(-20), IVec3::splat(20), |cell, _, _, _| {
                        [30, 60, 160, upper_alpha(cell)]
                    });
                    drained(&mut volume);
                    let before = seen_at(&volume, &cells);
                    let merged = volume.merge_layer_down(1);
                    assert!(merged.is_ok(), "{lower:?} under {upper:?}: {merged:?}");
                    drained(&mut volume);
                    let after = seen_at(&volume, &cells);
                    let tint_into_metal =
                        lower_metal && !upper_metal && upper_blend != Blend::Normal;
                    // A merge puts the pair together as on a flat, as it
                    // always has: a glaze's, a wash's or a contrast's pooling
                    // is not kept, and moves the colour by what it pooled.
                    let pools = lower_blend.reads_the_shape() || upper_blend.reads_the_shape();
                    for ((now, was), cell) in after.into_iter().zip(before).zip(&cells) {
                        let ((colour, finish), (was_colour, was_finish)) = (now, was);
                        let near = |a: f32, b: f32| (a - b).abs() <= 2.5 / 255.0;
                        let apart = colour.iter().zip(&was_colour).map(|(a, b)| a.abs_diff(*b));
                        let apart = apart.max().unwrap_or(0);
                        if pools {
                            most_pooled = most_pooled.max(apart);
                        } else {
                            assert!(
                                apart <= 1,
                                "{lower:?} under {upper:?} at {cell}: {colour:?} was {was_colour:?}"
                            );
                        }
                        assert!(
                            near(finish.flake, was_finish.flake) || tint_into_metal,
                            "{lower:?} under {upper:?} at {cell}: {finish:?} was {was_finish:?}"
                        );
                        if tint_into_metal {
                            // The metal only gains, by what the tint hid.
                            let gained = finish.metal - was_finish.metal;
                            assert!(gained >= -2.5 / 255.0, "{lower:?} under {upper:?} at {cell}");
                            most_metal = most_metal.max(gained);
                        } else {
                            assert!(
                                near(finish.metal, was_finish.metal),
                                "{lower:?} under {upper:?} at {cell}: {finish:?} was {was_finish:?}"
                            );
                        }
                    }
                    pairs += 1;
                }
            }
        }
    }
    eprintln!(
        "{pairs} pairs merged; a tint merged into a metal raised its share by {most_metal:.3} at \
         most; a pooling blend's colour moved by {most_pooled} levels at most"
    );
    // Measured: 3 levels and 0.102 of the finish.
    assert!(most_pooled <= 4, "a merge moved a pooling blend's colour by {most_pooled}");
    assert!(most_metal <= 0.12, "a tint merged into its metal raised it by {most_metal}");
}

/// The blend asked for alone is the active layer's own, whichever that is,
/// and a body with no layers of its own is one of plain paint.
#[test]
fn the_active_blend_is_the_active_layers() {
    let mut volume = ball();
    assert_eq!(volume.layers().active_blend(), Blend::Normal);
    volume.add_layer("Wash", Blend::Wash).expect("room");
    volume.add_layer("Varnish", Blend::Varnish).expect("room");
    for at in 0..volume.layers().len() {
        volume.set_active_layer(at);
        let layers = volume.layers();
        assert_eq!(layers.active_blend(), layers.metas()[at].blend, "layer {at}");
    }
}

/// The film over bare surface is seen over the colour the surface shows, and
/// a merge and a flatten keep it; paint that covers, and a film over it, are
/// what they were (issue 268).
#[test]
fn a_film_over_bare_surface_is_seen_over_its_colour() {
    let green = [92, 138, 88];
    let seen = |bare: [u8; 3], under: Option<Rgba>, blend: Blend| {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::ZERO, 8.0);
        let everywhere = (IVec3::splat(-20), IVec3::splat(20));
        if let Some(under) = under {
            volume.edit_paint(everywhere.0, everywhere.1, |_, _, _, _| under);
        }
        volume.add_layer("Film", blend).expect("room");
        volume.edit_paint(everywhere.0, everywhere.1, |_, _, _, _| [240, 200, 40, 255]);
        // Put together once over the clay, as a body painted before the
        // colour is changed is.
        volume.take_dirty(&mut Vec::new());
        volume.set_bare(bare);
        volume.take_dirty(&mut Vec::new());
        volume
    };
    let at = IVec3::new(8, 0, 0);
    for blend in [Blend::Glaze, Blend::Wash, Blend::Contrast, Blend::Multiply, Blend::Screen] {
        let over_clay = seen(CLAY, None, blend).display_paint().at(at);
        let mut volume = seen(green, None, blend);
        let over_green = volume.display_paint().at(at);
        assert_ne!(over_clay, over_green, "{blend:?} does not read the surface");
        // What a green coat under it gives, where nothing pools.
        if blend == Blend::Glaze {
            let coated = seen(CLAY, Some([92, 138, 88, 255]), blend).display_paint().at(at);
            assert_eq!(over_green, coated);
        }
        // A copy is over the same surface.
        assert_eq!(volume.duplicated(IVec3::ZERO).bare(), green);
        volume.flatten_layers().expect("room");
        volume.take_dirty(&mut Vec::new());
        if blend == Blend::Glaze || blend == Blend::Multiply || blend == Blend::Screen {
            // A flatten keeps no pooling, and a ball is a little convex.
            let flat = volume.display_paint().at(at);
            let near = flat.iter().zip(over_green).all(|(a, b)| a.abs_diff(b) <= 3);
            assert!(near, "{blend:?} flattened: {flat:?} for {over_green:?}");
        }
    }
    let covered = |bare| seen(bare, Some(RED), Blend::Wash).display_paint().at(at);
    assert_eq!(covered(CLAY), covered(green), "a wash over paint reads the bare surface");
    let plain = |bare| seen(bare, None, Blend::Normal).display_paint().at(at);
    assert_eq!(plain(CLAY), plain(green));
}
