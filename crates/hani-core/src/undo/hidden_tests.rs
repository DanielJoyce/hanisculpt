// SPDX-License-Identifier: AGPL-3.0-only

//! The history walked over a document whose bodies and folders are hidden and
//! shown between the changes (issue 908): it can always be gone back to its
//! first entry and forward again, each step is taken back to the bit by the one
//! the other way, and nothing a body is made of changes out of sight.

use glam::Vec3;
use proptest::prelude::*;

use crate::body::{Document, NodeId};
use crate::combine::BoolState;
use crate::project::{self, ProjectState};
use crate::undo::{Change, Entry, History, UndoOutcome};
use crate::volume::Volume;

#[derive(Debug, Clone, Copy)]
enum Step {
    /// What a body is made of: its shape, its mask, its layers.
    Shape(usize),
    Mask(usize),
    Layer(usize),
    /// The eye of a row, a body's or a folder's.
    Eye(usize),
    Name(usize),
    Group(usize),
    Into(usize, usize),
    /// A body beside this one, in the folder it is in.
    Beside(usize),
    Merge(usize),
    Delete(usize),
    /// Every body made again, and one more, in one entry: a gizmo's bake of a
    /// folder, a hollow.
    Several,
    /// The name of a layer.
    LayerName(usize),
    Ungroup(usize),
    /// Whether a folder combines what is in it.
    Combine(usize),
    Bake(usize),
    Undo,
    Redo,
}

fn ball() -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(Vec3::ZERO, 3.0);
    volume
}

fn in_a_file(doc: &Document) -> Vec<u8> {
    let mut bytes = Vec::new();
    project::write(&mut bytes, doc, &ProjectState::default()).expect("written in memory");
    bytes
}

/// What each body is made of, by its counts.
fn made_of(doc: &Document) -> Vec<(NodeId, (u64, u64, usize))> {
    doc.bodies()
        .map(|(id, volume)| {
            let layers = volume.layers().metas().len();
            (id, (volume.field_generation(), volume.mask().revision(), layers))
        })
        .collect()
}

/// The rows that no eye hides.
fn in_view(doc: &Document) -> Vec<NodeId> {
    let mut shown = Vec::new();
    doc.saved_visibility(&mut shown);
    doc.nodes().iter().zip(shown).filter(|(_, shown)| *shown).map(|(node, _)| node.id).collect()
}

/// Do `step`, and give the entry of it, if it can be done.
fn done(doc: &mut Document, step: Step) -> Option<Entry> {
    let in_hand = doc.active();
    let row = |at: usize| doc.nodes()[at % doc.node_count()].id;
    let body = |at: usize| {
        let bodies: Vec<NodeId> = doc.bodies().map(|(id, _)| id).collect();
        bodies[at % bodies.len()]
    };
    let folder = |at: usize| {
        let folders: Vec<_> = doc.nodes().iter().filter(|node| !node.is_body()).collect();
        (!folders.is_empty()).then(|| folders[at % folders.len()].id)
    };
    let outline = doc.outline();
    let changes = match step {
        Step::Shape(at) => {
            let body = body(at);
            let volume = doc.volume_mut(body)?;
            volume.begin_stroke();
            let low = Vec3::splat(at as f32 % 3.0 - 1.0);
            volume.edit_box(low, low + 1.5, |_, value| value + 0.25);
            vec![Change::Bricks { body, edit: volume.end_stroke()? }]
        }
        Step::Mask(at) => {
            let body = body(at);
            let volume = doc.volume_mut(body)?;
            let mask = volume.mask().cleared(volume.mask().is_free());
            vec![Change::WholeMask { body, mask: Box::new(volume.replace_mask(mask)) }]
        }
        Step::Layer(at) => {
            let body = body(at);
            let volume = doc.volume_mut(body)?;
            let (had, active) = (volume.layers().metas(), volume.layers().active_id());
            if !volume.base_coat([at as u8, 90, 40]) {
                return None;
            }
            let ids = volume.layers().metas().into_iter().map(|meta| meta.id);
            let ids = ids.filter(|id| had.iter().all(|was| was.id != *id)).collect();
            vec![Change::LayersAdded { body, ids, active }]
        }
        Step::Eye(at) | Step::Name(at) => {
            let mut meta = doc.meta(row(at))?;
            if matches!(step, Step::Eye(_)) {
                meta.visible = !meta.visible;
            } else {
                meta.name.push('+');
            }
            doc.set_meta(&meta);
            vec![Change::Outline { before: outline, after: doc.outline() }]
        }
        Step::Group(at) => {
            let id = row(at);
            doc.group(id, "Group")?.1
        }
        Step::Into(at, into) => {
            let (id, into) = (row(at), row(into));
            let into = doc.volume(into).is_none().then_some(into);
            doc.move_to_folder(id, into)?
        }
        Step::Beside(at) => {
            let (beside, id) = (body(at), doc.add_body("Added", ball()));
            let mut changes =
                vec![Change::NodeAdded { at: doc.index_of(id).expect("just added"), id }];
            let above = doc.nodes()[..doc.index_of(beside)?].iter().rev();
            let depth = doc.node(beside)?.depth();
            let folder = above.into_iter().find(|node| node.depth() < depth).map(|node| node.id);
            changes.extend(doc.move_to_folder(id, folder).unwrap_or_default());
            changes
        }
        Step::Merge(at) => {
            let id = row(at);
            return doc.merge_down(id).map(|outcome| outcome.entry);
        }
        Step::Delete(at) => {
            let id = row(at);
            doc.delete_subtree(id)?
        }
        Step::Several => {
            let ids: Vec<NodeId> = doc.bodies().map(|(id, _)| id).collect();
            let mut changes = Vec::new();
            for body in ids {
                let volume = Box::new(doc.replace_volume(body, ball())?);
                changes.push(Change::WholeVolume { body, volume });
            }
            let id = doc.add_body("Made", ball());
            changes.push(Change::NodeAdded { at: doc.index_of(id)?, id });
            changes
        }
        Step::LayerName(at) => {
            let body = body(at);
            let volume = doc.volume_mut(body)?;
            let (mut metas, active) = (volume.layers().metas(), volume.layers().active_id());
            metas.last_mut()?.name.push('+');
            let (metas, active) = volume.arrange_layers(metas, active);
            vec![Change::LayerSettings { body, metas, active }]
        }
        Step::Ungroup(at) => {
            let id = folder(at)?;
            doc.ungroup(id)?
        }
        Step::Combine(at) => {
            let id = folder(at)?;
            let state = doc.bool_state(id);
            vec![doc.set_bool_state(id, BoolState { combines: !state.combines, ..state })?]
        }
        Step::Bake(at) => {
            let id = folder(at)?;
            doc.bake_boolean(id).ok()?
        }
        Step::Undo | Step::Redo => return None,
    };
    Some(Entry::new(changes).with_hand_from(in_hand, doc))
}

/// One step of the history, and that what it changed of a body is in view: when
/// it is done, or when it begins, as a redo hides what the undo showed.
fn stepped(doc: &mut Document, history: &mut History, back: bool) -> Result<bool, TestCaseError> {
    let before = made_of(doc);
    let seen = in_view(doc);
    let outcome = if back { history.undo(doc) } else { history.redo(doc) };
    let UndoOutcome::Applied(step) = outcome else { return Ok(false) };
    let see = in_view(doc);
    for (id, now) in made_of(doc) {
        let changed = before.iter().any(|(was, made)| *was == id && *made != now);
        let seen = see.contains(&id) || (!back && seen.contains(&id));
        prop_assert!(!changed || seen, "{:?} changed out of sight: {:?}", id, step);
    }
    Ok(true)
}

fn walk(steps: &[Step]) -> Result<(), TestCaseError> {
    let mut doc = Document::from_volume(ball());
    doc.add_body("Second", ball());
    doc.add_body("Third", ball());
    let first = in_a_file(&doc);
    let mut history = History::default();
    // The document before each undo that can be redone.
    let (mut entries, mut ahead) = (0_usize, Vec::<Vec<u8>>::new());
    for (turn, step) in steps.iter().enumerate() {
        match step {
            Step::Undo => {
                let was = in_a_file(&doc);
                let went = stepped(&mut doc, &mut history, true)?;
                prop_assert_eq!(went, entries > 0, "turn {}", turn);
                if went {
                    // There, back and there again: the same each time.
                    let now = in_a_file(&doc);
                    prop_assert!(stepped(&mut doc, &mut history, false)?);
                    prop_assert!(in_a_file(&doc) == was, "turn {turn}: the redo is not its undo's");
                    prop_assert!(stepped(&mut doc, &mut history, true)?);
                    prop_assert!(in_a_file(&doc) == now, "turn {turn}: another undo came of it");
                    entries -= 1;
                    ahead.push(was);
                }
            }
            Step::Redo => {
                let went = stepped(&mut doc, &mut history, false)?;
                prop_assert_eq!(went, !ahead.is_empty(), "turn {}", turn);
                if let Some(was) = ahead.pop() {
                    prop_assert!(in_a_file(&doc) == was, "turn {turn}: the redo is not its undo's");
                    entries += 1;
                }
            }
            step => {
                if let Some(entry) = done(&mut doc, *step) {
                    history.push(entry);
                    entries += 1;
                    ahead.clear();
                }
            }
        }
    }

    // All the way back, and forward again.
    let mut passed = Vec::new();
    for _ in 0..entries {
        passed.push(in_a_file(&doc));
        prop_assert!(stepped(&mut doc, &mut history, true)?, "the history is stuck");
    }
    prop_assert!(!stepped(&mut doc, &mut history, true)?);
    prop_assert!(in_a_file(&doc) == first, "the first document did not come back");
    for was in passed.iter().rev() {
        prop_assert!(stepped(&mut doc, &mut history, false)?);
        prop_assert!(in_a_file(&doc) == *was, "another document came back");
    }
    Ok(())
}

fn step() -> impl Strategy<Value = Step> {
    let at = || 0_usize..8;
    prop_oneof![
        2 => at().prop_map(Step::Shape),
        2 => at().prop_map(Step::Mask),
        2 => at().prop_map(Step::Layer),
        5 => at().prop_map(Step::Eye),
        1 => at().prop_map(Step::Name),
        2 => at().prop_map(Step::Group),
        2 => (at(), at()).prop_map(|(at, into)| Step::Into(at, into)),
        1 => at().prop_map(Step::Beside),
        1 => at().prop_map(Step::Merge),
        1 => at().prop_map(Step::Delete),
        1 => Just(Step::Several),
        1 => at().prop_map(Step::LayerName),
        1 => at().prop_map(Step::Ungroup),
        2 => at().prop_map(Step::Combine),
        2 => at().prop_map(Step::Bake),
        4 => Just(Step::Undo),
        2 => Just(Step::Redo),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]
    #[test]
    fn the_history_is_walked_to_its_first_entry_and_back_whatever_is_hidden(
        steps in prop::collection::vec(step(), 1..32),
    ) {
        walk(&steps)?;
    }
}

/// A name given while a body is hidden, over a change to it: undoing the name
/// leaves open the eye that undoing the change opened, and all of it goes back.
#[test]
fn an_eye_opened_by_an_undo_stays_open_under_the_next() {
    let mut doc = Document::from_volume(ball());
    doc.add_body("Second", ball());
    let mut history = History::default();
    for step in [Step::Eye(1), Step::Name(0), Step::Layer(1)] {
        let entry = done(&mut doc, step).expect("it can be done");
        history.push(entry);
    }
    let hidden = doc.nodes()[1].id;
    let was = in_a_file(&doc);
    for _ in 0..2 {
        assert!(matches!(history.undo(&mut doc), UndoOutcome::Applied(_)));
        assert!(doc.node(hidden).expect("a body").visible, "it went out of sight again");
    }
    for _ in 0..2 {
        assert!(matches!(history.redo(&mut doc), UndoOutcome::Applied(_)));
    }
    assert!(in_a_file(&doc) == was);
}

/// A combining folder baked while its own eye is closed: its base comes out of
/// it, in view, and the undo puts the base back as it was under the folder, which
/// it shows.
#[test]
fn undoing_the_bake_of_a_hidden_folder_shows_it() {
    let mut doc = Document::from_volume(ball());
    doc.add_body("Second", ball());
    let mut history = History::default();
    let mut push = |doc: &mut Document, step| {
        history.push(done(doc, step).expect("it can be done"));
    };
    push(&mut doc, Step::Group(0));
    let folder = doc.nodes()[0].id;
    push(&mut doc, Step::Into(2, 0));
    push(&mut doc, Step::Combine(0));
    push(&mut doc, Step::Shape(1));
    push(&mut doc, Step::Eye(0));
    push(&mut doc, Step::Bake(0));
    let baked = in_a_file(&doc);
    for _ in 0..2 {
        let UndoOutcome::Applied(step) = history.undo(&mut doc) else {
            panic!("nothing was undone");
        };
        assert_eq!(step.opened, [folder]);
        assert!(doc.node(folder).expect("the folder").visible, "it was put back out of sight");
        assert!(matches!(history.redo(&mut doc), UndoOutcome::Applied(_)));
        assert!(in_a_file(&doc) == baked);
    }
}
