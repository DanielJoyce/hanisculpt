// SPDX-License-Identifier: AGPL-3.0-only

//! What a body looks like once another has been merged into it. See
//! [`super::joined`].

use glam::{IVec3, Vec3};
use proptest::prelude::*;

use super::Finish;
use super::field::{BARE, PaintBrick, PaintField, Rgba};
use super::layers::{Blend, LayerId, LayerMeta, MAX_LAYERS};
use super::stroke::Pigment;
use crate::body::{Document, NodeId};
use crate::brick::BrickCoord;
use crate::combine::{BakeRefusal, BoolOp, BoolState};
use crate::io::project::{self, ProjectState};
use crate::undo::{Entry, History};
use crate::volume::Volume;

const RED: Rgba = [200, 30, 20, 255];
const BLUE: Rgba = [20, 40, 210, 255];
const GOLD: Rgba = [210, 170, 60, 255];

fn ball(x: f32) -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(Vec3::new(x, 0.0, 0.0), 8.0);
    volume
}

/// All over the layer in hand.
fn coat(volume: &mut Volume, rgba: Rgba) {
    volume.edit_paint(IVec3::splat(-40), IVec3::splat(40), |_, _, _, _| rgba);
}

fn varnish(volume: &mut Volume, finish: Finish) {
    volume.coat(Pigment { finish, ..Pigment::PLAIN });
}

/// A layer over the one in hand, of `meta`'s settings.
fn over(volume: &mut Volume, meta: LayerMeta) {
    volume.add_layer(meta.name.clone(), meta.blend).expect("room");
    let at = volume.layers().active();
    let id = volume.layers().active_id();
    volume.set_layer_meta(at, LayerMeta { id, ..meta });
}

/// Red, gold metal over the top half, chrome over a slab of it, and satin
/// over the lot.
fn finished(x: f32) -> Volume {
    let mut volume = ball(x);
    coat(&mut volume, RED);
    let above = |at: f32, rgba: Rgba| move |here: Vec3| if here.y > at { rgba } else { BARE };
    for (chrome, from) in [(false, above(0.0, GOLD)), (true, above(4.0, BLUE))] {
        let name = if chrome { "Chrome" } else { "Metal" };
        over(&mut volume, LayerMeta { metal: true, chrome, ..LayerMeta::plain(0, name) });
        volume.edit_paint(IVec3::splat(-40), IVec3::splat(40), |_, at, _, _| from(at));
    }
    over(&mut volume, LayerMeta { blend: Blend::Varnish, ..LayerMeta::plain(0, "Varnish") });
    varnish(&mut volume, Finish::Satin);
    volume
}

/// The colour and the finish seen at a voxel.
fn seen(volume: &mut Volume, cell: IVec3) -> (Rgba, Rgba) {
    volume.take_dirty(&mut Vec::new());
    (volume.display_paint().at(cell), volume.layers().finish().at(cell))
}

fn near(one: (Rgba, Rgba), other: (Rgba, Rgba)) -> bool {
    let close = |a: Rgba, b: Rgba| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 3);
    close(one.0, other.0) && close(one.1, other.1)
}

/// The voxels round both balls that `volume` has material at.
fn material(volume: &Volume) -> Vec<IVec3> {
    let along = |from: i32| (from..=9).step_by(2);
    (-20..=20)
        .step_by(2)
        .flat_map(|x| along(-9).flat_map(move |y| along(-9).map(move |z| IVec3::new(x, y, z))))
        .filter(|cell| volume.has_material_at(*cell))
        .collect()
}

/// `from` over `into` in a document of the two, and which is which.
fn pair(from: Volume, into: Volume) -> (Document, NodeId, NodeId) {
    let mut doc = Document::from_volume(from);
    let upper = doc.active();
    let lower = doc.add_body("Lower", into);
    (doc, upper, lower)
}

/// That `merged` looks as `from` did where that has painted material, and as
/// `into` did elsewhere.
fn assert_worn(merged: &mut Volume, from: &mut Volume, into: &mut Volume, what: &str) {
    let (mut theirs, mut ours) = (0, 0);
    for cell in material(merged) {
        let came = seen(from, cell);
        let comes = from.has_material_at(cell) && came != (BARE, BARE);
        let wanted = if comes { came } else { seen(into, cell) };
        let got = seen(merged, cell);
        assert!(near(got, wanted), "{what}: {cell} shows {got:?} and not {wanted:?}");
        if comes { theirs += 1 } else { ours += 1 }
    }
    assert!(theirs > 100 && ours > 100, "{what}: the fixture, {theirs} came and {ours} did not");
}

/// The bodies a merge is tried into: whatever its layers are and whichever
/// is in hand, what comes in looks as it did.
fn targets() -> Vec<(&'static str, Volume)> {
    let painted = || {
        let mut volume = ball(-6.0);
        coat(&mut volume, BLUE);
        volume
    };
    let mut hidden = painted();
    over(&mut hidden, LayerMeta { visible: false, ..LayerMeta::plain(0, "Hidden") });
    coat(&mut hidden, GOLD);
    let mut varnished = painted();
    over(&mut varnished, LayerMeta { blend: Blend::Varnish, ..LayerMeta::plain(0, "V") });
    varnish(&mut varnished, Finish::Gloss);
    // Not a wash, which pools by the shape: a merge gives it another crease.
    let mut tinted = painted();
    over(&mut tinted, LayerMeta { blend: Blend::Multiply, ..LayerMeta::plain(0, "Tint") });
    coat(&mut tinted, GOLD);
    let mut faint = painted();
    over(&mut faint, LayerMeta { opacity: 0.4, metal: true, ..LayerMeta::plain(0, "Faint") });
    coat(&mut faint, GOLD);
    vec![
        ("bare", ball(-6.0)),
        ("painted", painted()),
        ("a hidden layer in hand", hidden),
        ("a varnish in hand", varnished),
        ("a tint in hand", tinted),
        ("a faint metal in hand", faint),
        ("finished", finished(-6.0)),
    ]
}

/// The ticket: a merge keeps the metal, the chrome and the varnish, and the
/// plain paint too whatever layer is in hand.
#[test]
fn a_merge_looks_as_the_two_did() {
    for (what, into) in targets() {
        let mut plain = ball(6.0);
        coat(&mut plain, RED);
        for (kind, from) in [("plain", plain), ("finished", finished(6.0)), ("bare", ball(6.0))] {
            let (mut from_was, mut into_was) =
                (from.duplicated(IVec3::ZERO), into.duplicated(IVec3::ZERO));
            let active = into.layers().active_id();
            let (mut doc, upper, lower) = pair(from, into.duplicated(IVec3::ZERO));
            doc.merge_down(upper).expect("a body below");
            let merged = doc.volume_mut(lower).expect("the lower stays");
            assert_eq!(merged.layers().active_id(), active, "{what}: another layer is in hand");
            if kind == "bare" {
                let same = merged.layers().metas() == into_was.layers().metas();
                assert!(same, "{what}: a bare body brought a layer");
                continue;
            }
            assert_worn(merged, &mut from_was, &mut into_was, &format!("{kind} into {what}"));
        }
    }
}

/// A second body with the same finishes goes on the layers the first made.
#[test]
fn a_layer_of_the_kind_is_used_before_one_is_added() {
    let (mut doc, upper, lower) = pair(finished(6.0), ball(-6.0));
    doc.merge_down(upper).expect("a body below");
    let once = doc.volume(lower).expect("the body").layers().metas();
    let names: Vec<&str> = once.iter().map(|meta| meta.name.as_str()).collect();
    assert_eq!(names, ["Paint", "Metal", "Chrome", "Varnish"]);

    let into = doc.volume(lower).expect("the body").duplicated(IVec3::ZERO);
    let (mut doc, upper, lower) = pair(finished(0.0), into);
    doc.merge_down(upper).expect("a body below");
    assert_eq!(doc.volume(lower).expect("the body").layers().metas(), once);
}

/// The layer in hand is passed over where it lies on top of those that would
/// take the rest: each merge into such a body added a metal and a varnish
/// over it.
#[test]
fn paint_in_hand_on_top_makes_no_layer_the_body_has() {
    let mut into = finished(-6.0);
    over(&mut into, LayerMeta::plain(0, "Top"));
    let had = into.layers().metas();
    let mut ours = into.duplicated(IVec3::ZERO);
    let (mut doc, upper, lower) = pair(finished(6.0), into);
    doc.merge_down(upper).expect("a body below");
    let merged = doc.volume_mut(lower).expect("the body");
    assert_eq!(merged.layers().metas(), had);
    assert_worn(merged, &mut finished(6.0), &mut ours, "paint on top in hand");
}

fn undo(history: &mut History, doc: &mut Document) {
    let shown = vec![true; doc.node_count()];
    history.undo(doc, &shown);
}

fn redo(history: &mut History, doc: &mut Document) {
    let shown = vec![true; doc.node_count()];
    history.redo(doc, &shown);
}

/// What a layer holds, in an order that can be compared.
type Bricks = std::collections::BTreeMap<BrickCoord, PaintBrick>;

/// The layers of a body, what is on each, and the one in hand.
fn left(doc: &Document, id: NodeId) -> (Vec<(LayerMeta, Bricks)>, LayerId) {
    let volume = doc.volume(id).expect("the body is there");
    let bricks = |field: &PaintField| field.bricks().iter().map(|(c, b)| (*c, b.clone())).collect();
    let stack = volume.layer_stack().into_iter().map(|(meta, field)| (meta, bricks(field)));
    (stack.collect(), volume.layers().active_id())
}

/// Undone, the layers it added are gone and every layer holds what it did;
/// redone, it is the merge again.
#[test]
fn a_merge_that_adds_layers_is_undone_whole() {
    for (what, into) in targets() {
        let (mut doc, upper, lower) = pair(finished(6.0), into);
        let before = left(&doc, lower);
        let outcome = doc.merge_down(upper).expect("a body below");
        let merged = left(&doc, lower);
        let mut history = History::new(crate::DEFAULT_HISTORY_BUDGET);
        history.push(outcome.entry);
        for _ in 0..2 {
            undo(&mut history, &mut doc);
            assert!(left(&doc, lower) == before, "{what}: the undo left the layers changed");
            redo(&mut history, &mut doc);
            assert!(left(&doc, lower) == merged, "{what}: the redo is another merge");
        }
    }
}

/// A combining folder of a plain ball and a finished one added to it.
fn folder(blend: u8, base: Volume) -> (Document, NodeId, NodeId) {
    let (mut doc, first, second) = pair(base, finished(6.0));
    let (folder, _) = doc.group(first, "Pair").expect("room for a folder");
    doc.move_to_folder(second, Some(folder)).expect("moved");
    doc.set_bool_state(folder, BoolState { combines: true, ..BoolState::default() });
    doc.set_bool_state(second, BoolState { op: BoolOp::Add, blend, ..BoolState::default() });
    doc.refresh_booleans(&mut Vec::new());
    (doc, folder, first)
}

/// A bake keeps the finishes too, with a hard edge and a soft one, and is
/// undone whole.
#[test]
fn a_bake_looks_as_its_rows_did() {
    for blend in [0, 4] {
        let mut base = ball(-6.0);
        coat(&mut base, BLUE);
        let (mut doc, folder, first) = folder(blend, base.duplicated(IVec3::ZERO));
        let before = left(&doc, first);
        let changes = doc.bake_boolean(folder).expect("baked");
        let baked = doc.volume_mut(first).expect("the base stays");
        assert_worn(baked, &mut finished(6.0), &mut base, &format!("a join of {blend}"));
        let mut history = History::new(crate::DEFAULT_HISTORY_BUDGET);
        history.push(Entry::new(changes));
        undo(&mut history, &mut doc);
        assert!(left(&doc, first) == before);
    }
}

/// A body with every layer it can have, none of which takes a metal.
fn full() -> Volume {
    let mut volume = ball(-6.0);
    while volume.layers().len() < MAX_LAYERS {
        volume.add_layer("More", Blend::Normal).expect("room");
    }
    volume
}

/// Where the layers would be more than a body holds, the merge and the bake
/// are refused with nothing changed; and not where the body has the layers.
#[test]
fn what_would_need_too_many_layers_is_refused_before_it_is_begun() {
    let (mut doc, upper, lower) = pair(finished(6.0), full());
    let before = left(&doc, lower);
    assert!(doc.merge_has_room(upper).is_err());
    assert!(doc.merge_down(upper).is_none());
    assert_eq!(doc.body_count(), 2, "a refused merge took a body");
    assert!(left(&doc, lower) == before);

    let (mut doc, folder, first) = folder(0, full());
    assert!(matches!(doc.bake_boolean(folder), Err(BakeRefusal::Layers(_))));
    assert_eq!(doc.body_count(), 2, "a refused bake took a body");
    assert!(left(&doc, first) == before);

    let mut plain = ball(6.0);
    coat(&mut plain, RED);
    let (mut doc, upper, _) = pair(plain, full());
    assert!(doc.merge_down(upper).is_some(), "plain paint wants no layer more");
}

/// What a merge put on the layers it added is saved and opened with them.
#[test]
fn a_merged_body_opens_as_it_was_saved() {
    let (mut doc, upper, lower) = pair(finished(6.0), ball(-6.0));
    doc.merge_down(upper).expect("a body below");
    let was = left(&doc, lower);
    let mut bytes = Vec::new();
    project::write(&mut bytes, &doc, &ProjectState::default()).expect("written");
    let (opened, _) = project::read(&mut bytes.as_slice()).expect("read");
    assert!(left(&opened, opened.active()) == was);
}

/// A split leaves every part the layers of the whole, finish and all.
#[test]
fn a_split_keeps_every_finish() {
    let mut whole = finished(-10.0);
    whole.begin_stroke();
    whole.union_from(&finished(10.0));
    drop(whole.end_stroke());
    let (mut left, mut right) = (finished(-10.0), finished(10.0));
    let mut doc = Document::from_volume(whole);
    let plan = doc.split_plan(doc.active()).expect("a body");
    let outcome = doc.split(plan).expect("two balls");
    assert_eq!(outcome.bodies.len(), 2);
    let mut checked = 0;
    for id in outcome.bodies {
        let part = doc.volume_mut(id).expect("a part");
        for cell in material(part) {
            let was = if cell.x < 0 { &mut left } else { &mut right };
            let (got, wanted) = (seen(part, cell), seen(was, cell));
            assert!(near(got, wanted), "{cell} shows {got:?} and not {wanted:?}");
            checked += 1;
        }
    }
    assert!(checked > 200, "the fixture: {checked}");
}

proptest! {
    /// Whatever the stack and whichever layer is in hand, each kind goes over
    /// the one before it on a layer that shows it as it is.
    #[test]
    fn each_kind_goes_over_the_last(
        stack in proptest::collection::vec(
            (any::<bool>(), any::<bool>(), any::<bool>(), 0usize..4, any::<bool>()), 1..8),
        active in 0usize..8,
        kinds in proptest::sample::subsequence(super::joined::Kind::FLAT.to_vec(), 0..=5),
    ) {
        let metas: Vec<LayerMeta> = stack
            .iter()
            .zip(0..)
            .map(|((visible, metal, chrome, blend, whole), id)| LayerMeta {
                visible: *visible,
                metal: *metal,
                chrome: *chrome,
                blend: [Blend::Normal, Blend::Wash, Blend::Varnish, Blend::Normal][*blend],
                opacity: if *whole { 1.0 } else { 0.5 },
                ..LayerMeta::plain(id, "L")
            })
            .collect();
        let active = metas[active % metas.len()].id;
        let mut after = metas.clone();
        let places = super::joined::places(&metas, active, &kinds);
        for (kind, (at, new)) in kinds.iter().zip(&places) {
            if *new {
                after.insert(*at, kind.layer(99));
            }
        }
        for (kind, (at, _)) in kinds.iter().zip(&places) {
            prop_assert!(kind.takes(&after[*at]), "{:?} on {:?}", kind, after[*at]);
        }
        prop_assert!(places.windows(2).all(|pair| pair[0].0 < pair[1].0));
        let kept: Vec<_> = after.iter().filter(|meta| meta.id != 99).cloned().collect();
        prop_assert_eq!(kept, metas, "the layers it had keep their order");
    }
}
