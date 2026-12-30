// SPDX-License-Identifier: AGPL-3.0-only

//! Which body is in hand after an undo and a redo (issue 811), over any run
//! of what is done to a document.

use glam::Vec3;
use proptest::prelude::*;

use crate::body::{Document, NodeId};
use crate::undo::{Change, Entry, History, UndoOutcome};
use crate::volume::Volume;

#[derive(Debug, Clone, Copy)]
enum Step {
    /// The body of this row is taken in hand, as by a press on it: no entry.
    Pick(usize),
    /// A body added, and taken in hand or not.
    Add {
        taken: bool,
    },
    /// This row goes, a folder with all in it.
    Delete(usize),
    Merge(usize),
    Group(usize),
    /// The settings of the row in hand: an entry that moves nothing.
    Setting,
    Undo,
    Redo,
}

fn ball() -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(Vec3::ZERO, 3.0);
    volume
}

type Hands = (NodeId, NodeId);

/// Take `steps` in turn, and hold the hand after each undo and redo to the
/// rule.
fn hold(steps: &[Step]) -> Result<(), TestCaseError> {
    let mut doc = Document::from_volume(ball());
    doc.add_body("Second", ball());
    doc.add_body("Third", ball());
    let mut history = History::default();
    // The hand before and after the operation of each entry.
    let (mut done, mut undone): (Vec<Hands>, Vec<Hands>) = (Vec::new(), Vec::new());
    for (turn, step) in steps.iter().enumerate() {
        let in_hand = doc.active();
        let row = |at: usize| doc.nodes()[at % doc.node_count()].id;
        let entry = match *step {
            Step::Pick(at) => {
                let body = row(at);
                if doc.volume(body).is_some() {
                    doc.set_active(body);
                }
                None
            }
            Step::Add { taken } => {
                let id = doc.add_body("Added", ball());
                let at = doc.index_of(id).expect("just added");
                if !taken {
                    doc.set_active(in_hand);
                }
                Some(Entry::new(vec![Change::NodeAdded { at, id }]).with_hand_from(in_hand, &doc))
            }
            Step::Delete(at) => {
                let id = row(at);
                doc.delete_subtree(id)
                    .map(|changes| Entry::new(changes).with_hand_from(in_hand, &doc))
            }
            Step::Merge(at) => {
                let id = row(at);
                doc.merge_down(id).map(|outcome| outcome.entry)
            }
            Step::Group(at) => {
                let id = row(at);
                doc.group(id, "Group".to_string()).map(|(_, changes)| Entry::new(changes))
            }
            Step::Setting => {
                let state = doc.bool_state(in_hand);
                Some(Entry::new(vec![Change::Boolean { id: in_hand, state }]))
            }
            Step::Undo | Step::Redo => {
                let back = matches!(step, Step::Undo);
                let shown = vec![true; doc.node_count()];
                let (from, to) =
                    if back { (&mut done, &mut undone) } else { (&mut undone, &mut done) };
                let outcome = if back {
                    history.undo(&mut doc, &shown)
                } else {
                    history.redo(&mut doc, &shown)
                };
                let Some((before, after)) = from.pop() else {
                    prop_assert!(matches!(outcome, UndoOutcome::Nothing), "turn {turn}");
                    continue;
                };
                prop_assert!(matches!(outcome, UndoOutcome::Applied(_)), "turn {turn}");
                let now = doc.active();
                prop_assert!(doc.volume(now).is_some(), "turn {turn}: no body in hand");
                let hands = if before != after {
                    // Whichever body has been taken in hand since.
                    prop_assert_eq!(now, if back { before } else { after }, "turn {}", turn);
                    (before, after)
                } else if doc.volume(in_hand).is_some() {
                    prop_assert_eq!(now, in_hand, "turn {}: it did not move the hand", turn);
                    (before, after)
                } else if back {
                    // The body in hand went with this step, and comes back
                    // in hand with the next the other way.
                    (now, in_hand)
                } else {
                    (in_hand, now)
                };
                to.push(hands);
                None
            }
        };
        if let Some(entry) = entry {
            history.push(entry);
            done.push((in_hand, doc.active()));
            undone.clear();
        }
    }
    Ok(())
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        2 => (0usize..8).prop_map(Step::Pick),
        2 => any::<bool>().prop_map(|taken| Step::Add { taken }),
        2 => (0usize..8).prop_map(Step::Delete),
        2 => (0usize..8).prop_map(Step::Merge),
        1 => (0usize..8).prop_map(Step::Group),
        1 => Just(Step::Setting),
        5 => Just(Step::Undo),
        3 => Just(Step::Redo),
    ]
}

proptest! {
    /// An undo puts the body in hand that was there before the operation,
    /// and a redo the one the operation left there, whatever has been picked
    /// since; and neither moves the hand for an operation that did not.
    #[test]
    fn the_hand_goes_back_with_each_undo_and_on_with_each_redo(
        steps in prop::collection::vec(step(), 1..24),
    ) {
        hold(&steps)?;
    }
}

/// A body added beside the one in hand, then taken in hand, then its adding
/// undone: the hand goes to a body that is there, and the redo gives the
/// added one back to it.
#[test]
fn a_body_in_hand_that_goes_with_an_undo_is_in_hand_again_with_the_redo() {
    let steps = [Step::Add { taken: false }, Step::Pick(3), Step::Undo, Step::Redo, Step::Undo];
    hold(&steps).expect("the hand goes with the body and comes back with it");
}
