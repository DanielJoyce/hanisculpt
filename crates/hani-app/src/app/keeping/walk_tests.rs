// SPDX-License-Identifier: AGPL-3.0-only

//! What *Save* writes of a size and a strength, and what is said of the
//! brush in hand, held to one rule over any road a person takes.
//!
//! Three rounds of the review of pull request 826 each found a road on
//! which a number was written that was not in hand, or was in hand and not
//! told. The third found it by a random walk, which this is. It does not
//! read a brush file again, change the lattice or import a pack.

use proptest::prelude::*;

use hani_core::PatternKind;
use hani_core::brush::compound::Actions;
use hani_core::solid::Form;

use super::super::Insert;
use super::super::test_support::{app_of_its_own_over, app_over};
use super::*;
use crate::app::{AddMessage, BrushMessage, DocumentMessage, Rail, WorkspaceMessage};

/// A road's step. Those of a hand first.
#[derive(Debug, Clone, Copy)]
enum Step {
    Size(f32),
    Strength(f32),
    Choose(&'static str),
    /// The newest of the user's own brushes, if there is one.
    ChooseOwn,
    Family(BrushKind),
    Effect(Actions),
    Stamp(bool),
    /// How far apart the stamps of a row are: none, and it is no row.
    Along(f32),
    Lead(f32),
    Pattern(PatternKind),
    Part(Option<Insert>),
    Rail(Rail),
    Workspace(Workspace),
    Save,
    SaveAs,
    Revert,
    /// The brush in hand forgotten, or the first of it restored.
    Restore,
    /// What the application does to a size.
    Scale(f32),
    Open,
    Restart,
}

const NAMES: [&str; 7] =
    ["Draw", "Clay", "Fine crease", "Rivet row", "Rivets", "Simple shapes", "Cable"];

fn step() -> impl Strategy<Value = Step> {
    use proptest::sample::select;
    prop_oneof![
        4 => select(vec![2.0, 5.5, 8.0]).prop_map(Step::Size),
        2 => select(vec![0.2, 0.7]).prop_map(Step::Strength),
        5 => select(NAMES.to_vec()).prop_map(Step::Choose),
        1 => Just(Step::ChooseOwn),
        1 => select(vec![BrushKind::Draw, BrushKind::Clay, BrushKind::Pinch])
            .prop_map(Step::Family),
        2 => select(vec![Actions::DRAW, Actions::SMOOTH, Actions::PINCH]).prop_map(Step::Effect),
        1 => any::<bool>().prop_map(Step::Stamp),
        2 => select(vec![0.0, 1.5]).prop_map(Step::Along),
        1 => select(vec![0.0, 9.0]).prop_map(Step::Lead),
        1 => select(vec![PatternKind::None, PatternKind::Scales]).prop_map(Step::Pattern),
        2 => select(vec![None, Some(Insert::Shape(Form::Ball)), Some(Insert::Laid)])
            .prop_map(Step::Part),
        3 => select(vec![Rail::Move, Rail::Paint, Rail::Brush, Rail::Mask]).prop_map(Step::Rail),
        3 => select(vec![Workspace::Sculpt, Workspace::Transform, Workspace::Paint])
            .prop_map(Step::Workspace),
        4 => Just(Step::Save),
        2 => Just(Step::SaveAs),
        1 => Just(Step::Revert),
        1 => Just(Step::Restore),
        2 => select(vec![0.5, 1.5]).prop_map(Step::Scale),
        1 => Just(Step::Open),
        1 => Just(Step::Restart),
    ]
}

fn update(app: &mut Hani, message: Message) {
    drop(app.update(message));
}

fn studio(app: &mut Hani, message: StudioMessage) {
    update(app, Message::Studio(message));
}

fn choose(app: &mut Hani, name: &str) {
    let palette = app.studio.presets.palette();
    let at = palette.iter().position(|(preset, _)| preset.name == name);
    studio(app, StudioMessage::PresetChosen(at.expect("a brush of the palette")));
}

fn take(app: &mut Hani, step: Step, file: &std::path::Path) {
    match step {
        // As far as the slider goes.
        Step::Size(size) => update(app, Message::Brush(BrushMessage::Radius(app.fitted(size)))),
        Step::Strength(strength) => update(app, Message::Brush(BrushMessage::Strength(strength))),
        Step::Choose(name) => choose(app, name),
        Step::ChooseOwn => {
            let own = app.studio.presets.list.iter().rev().find(|held| held.name.contains("Own"));
            if let Some(name) = own.map(|held| held.name.clone()) {
                choose(app, &name);
            }
        }
        Step::Family(kind) => update(app, Message::Brush(BrushMessage::Kind(kind))),
        Step::Effect(actions) => studio(app, StudioMessage::ActionsChosen(actions)),
        Step::Stamp(on) => studio(app, StudioMessage::StampToggled(on)),
        Step::Along(along) => studio(app, StudioMessage::StampAlongChanged(along)),
        Step::Lead(lead) => studio(app, StudioMessage::LazyChanged(lead)),
        Step::Pattern(kind) => update(app, Message::Brush(BrushMessage::Pattern(kind))),
        Step::Part(part) => update(app, Message::Add(AddMessage::Chosen(part))),
        Step::Rail(rail) => update(app, Message::RailChosen(rail)),
        Step::Workspace(workspace) => {
            update(app, Message::Workspace(WorkspaceMessage::Chosen(workspace)))
        }
        Step::Save => update(app, Message::Keep(KeepMessage::Save)),
        Step::SaveAs => {
            let name = app.studio.presets.numbered(&app.places, "Own 1");
            update(app, Message::Keep(KeepMessage::SaveAsOpened));
            update(app, Message::Keep(KeepMessage::SaveAsNamed(name)));
            update(app, Message::Keep(KeepMessage::SaveAsKept));
        }
        Step::Revert => update(app, Message::Keep(KeepMessage::Revert)),
        Step::Restore => {
            if let Some(at) = app.taken_up().map(|taken| taken.at) {
                studio(app, StudioMessage::PresetRemoved(at));
            }
        }
        Step::Scale(by) => {
            let (lo, hi) = app.doc.active_volume().surface_bounds().expect("a model");
            app.set_working_size((hi - lo).max_element() * by);
        }
        Step::Open => {
            update(app, Message::Document(DocumentMessage::OpenRecent(file.to_path_buf())))
        }
        Step::Restart => {
            *app = app_over(app.places.clone());
            app.page = None;
            app.palette_at_start();
        }
    }
}

fn near(one: f32, other: f32) -> bool {
    (one - other).abs() <= 1.0e-3 * one.abs().max(other.abs())
}

/// The kept brush in hand, and the brush in hand itself.
struct Told {
    taken: TakenUp,
    size: f32,
    strength: f32,
}

fn told(app: &Hani) -> Option<Told> {
    let now = app.preset_now(String::new());
    let (size, strength) = (now.size_mm?, now.strength?);
    app.taken_up().filter(|_| app.tool != super::super::Tool::Mask).map(|taken| Told {
        taken,
        size,
        strength,
    })
}

/// A number *Save* writes is the one in hand. One the brush says and that
/// is not in hand stands only where the application has `moved` the one in
/// hand, and not a person.
fn written_is_in_hand(
    said: Option<f32>,
    written: Option<f32>,
    now: f32,
    moved: bool,
) -> Result<(), TestCaseError> {
    match (said, written) {
        (None, None) => {}
        (Some(said), Some(written)) if moved && said == written => {}
        (_, Some(written)) => prop_assert!(near(written, now), "{written} written, {now} in hand"),
        (Some(said), None) => prop_assert!(false, "{said} was said, and is said no more"),
    }
    Ok(())
}

/// A number a person has set: whose, what it was, and what it is.
struct ByHand {
    brush: String,
    was: f32,
    now: f32,
}

impl ByHand {
    /// Set again, it was what it was at first.
    fn add(all: &mut Vec<Self>, set: Option<Self>) {
        let Some(set) = set else {
            return;
        };
        match all.iter_mut().find(|held| held.brush == set.brush && near(held.now, set.was)) {
            Some(held) => held.now = set.now,
            None => all.push(set),
        }
    }

    /// Whether it is the one in hand, and not put back to what it was.
    fn is_in_hand(&self, now: f32) -> bool {
        near(self.now, now) && !near(self.was, now)
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// By any road: what Save writes of the size and the strength is in
    /// hand, or is the brush's own and stood for by what is; the heading,
    /// the lit tile and Save agree; what a person changes reads as changed,
    /// what the application does to the model does not, and what is just
    /// taken up, saved, kept or put back does not either.
    #[test]
    fn save_writes_what_is_in_hand_and_the_heading_says_so(
        steps in proptest::collection::vec(step(), 1..12)
    ) {
        let mut app = app_of_its_own_over(6.0);
        app.page = None;
        let file = app.places.data_file("walk.hani").expect("a data directory");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        app.save_project(&file);
        // Whether the application has moved the sizes, and the strengths;
        // and those a person has set since the brush was taken up or kept,
        // by the kept brush's name, since Move's and the mask's are other
        // numbers. A change of what a brush does may bring out a number
        // that no person has set, so one counts while it is in hand.
        let mut moved = (false, false);
        let mut by_hand: [Vec<ByHand>; 2] = Default::default();
        // The brushes whose size or strength was set at all: scaled, one
        // may come by chance to what the kept brush says, and leave it.
        let mut touched: Vec<String> = Vec::new();
        let mut whose = app.brush_owners().radius;
        for step in steps {
            let before = told(&app);
            let held = app.taken_up().map(|taken| taken.preset.name);
            let is_open = app.document_path() == Some(file.as_path());
            take(&mut app, step, &file);
            let name = before.as_ref().map(|was| was.taken.preset.name.clone());
            let set = |was: fn(&Told) -> f32| {
                let (before, now) = (before.as_ref()?, told(&app)?);
                Some(ByHand { brush: name.clone()?, was: was(before), now: was(&now) })
            };
            if matches!(step, Step::Size(_) | Step::Strength(_)) {
                touched.extend(name.clone());
            }
            match step {
                Step::Scale(by) => {
                    moved.0 = true;
                    for size in &mut by_hand[0] {
                        size.was = app.fitted(size.was * by);
                        size.now = app.fitted(size.now * by);
                    }
                }
                // The strengths stay as set over any sculpt, and the sizes over
                // the one that is open already (`app/tool_own/between_runs.rs`).
                Step::Open => {
                    moved = (true, true);
                    if is_open {
                        for size in &mut by_hand[0] {
                            size.was = app.fitted(size.was);
                            size.now = app.fitted(size.now);
                        }
                    } else {
                        by_hand[0].clear();
                    }
                }
                Step::Size(_) => ByHand::add(&mut by_hand[0], set(|told| told.size)),
                Step::Strength(_) => ByHand::add(&mut by_hand[1], set(|told| told.strength)),
                // The new brush has them now, under the mask too.
                Step::SaveAs => {
                    for set in &mut by_hand {
                        set.retain(|set| Some(&set.brush) != held.as_ref());
                    }
                }
                Step::Restart => {
                    moved = (false, false);
                    by_hand = Default::default();
                }
                _ => {}
            }
            // A family, and the rail's Move and Paint, are taken up as a tile
            // is, at the size and strength they were left at; and so is the
            // brush a change of effect or stamp makes of another, and the
            // one that is left when another is forgotten. Under the mask too.
            let holds = app.taken_up().map(|taken| taken.preset.name);
            let taken_anew = match step {
                Step::Family(_) | Step::Rail(Rail::Move | Rail::Paint) => true,
                Step::Effect(_) | Step::Stamp(_) | Step::Restore => held != holds,
                _ => false,
            };
            // A size set by hand and scaled may come by chance to what the kept
            // brush says, and is not told as changed. Another tool that starts
            // with it, as a change of what the brush does brings one out, has
            // the brush's size and no longer one that a person set.
            let owner = app.brush_owners().radius;
            let size = app.own(owner).radius;
            if std::mem::replace(&mut whose, owner) != owner
                && app.kept_says().0.is_some_and(|says| near(app.fitted(says), size))
            {
                by_hand[0].retain(|set| Some(&set.brush) != holds.as_ref());
            }
            let Some(now) = told(&app) else {
                if taken_anew || matches!(step, Step::Choose(_) | Step::ChooseOwn | Step::Revert) {
                    for set in &mut by_hand {
                        set.retain(|set| Some(&set.brush) != holds.as_ref());
                    }
                }
                continue;
            };
            let (kept, saved) = (&now.taken.preset, &now.taken.saved);
            let set = |number: usize, now: f32| {
                by_hand[number].iter().any(|set| set.brush == kept.name && set.is_in_hand(now))
            };
            // A size the document holds down stands for the one the brush
            // says, and is what its tile gives.
            let held_to = kept.size_mm.map(|size| app.fitted(size));
            let is = |said: Option<f32>, now: f32| said.is_some_and(|said| near(said, now));
            let set = (set(0, now.size) && !is(held_to, now.size), set(1, now.strength));
            written_is_in_hand(kept.size_mm, saved.size_mm, now.size, moved.0 && !set.0)?;
            written_is_in_hand(kept.strength, saved.strength, now.strength, moved.1 && !set.1)?;

            let changed = now.taken.changed;
            let heading = app.live_brush_name();
            prop_assert_eq!(heading.ends_with(", CHANGED"), changed, "{}", heading);
            prop_assert_eq!(app.changed_from().is_some(), changed);
            // The tile goes dark but for a number the kept brush leaves to
            // the hand.
            let says = |kept: Option<f32>, saved: Option<f32>| kept.is_none() || kept == saved;
            let as_kept = kept.is(saved)
                && says(kept.size_mm, saved.size_mm)
                && says(kept.strength, saved.strength);
            prop_assert_eq!(app.lit(), as_kept.then_some(now.taken.at));
            prop_assert!(changed || as_kept, "unchanged, and not as it is kept");

            let status = app.status.words();
            let fresh = match step {
                Step::Choose(name) => kept.name == name,
                Step::Save => status.starts_with("brush saved"),
                Step::SaveAs => status.starts_with("brush kept"),
                Step::Revert => status.starts_with("brush back"),
                _ => false,
            };
            prop_assert!(!(fresh && changed), "changed after {:?}: {}", step, status);
            let fresh = fresh || taken_anew;
            if fresh {
                touched.retain(|name| *name != kept.name);
                for set in &mut by_hand {
                    set.retain(|set| set.brush != kept.name);
                }
            }
            // What a person set is told for as long as it is in hand.
            for (set, said, now) in [
                (set.0 && !fresh, held_to, now.size),
                (set.1 && !fresh, kept.strength, now.strength),
            ] {
                prop_assert!(!set || changed || is(said, now), "{now} set, untold after {step:?}");
            }
            let Some(before) = before.filter(|was| was.taken.preset == *kept) else {
                continue;
            };
            // Changed, but where it is put to what the kept brush says.
            if !before.taken.changed {
                match step {
                    Step::Size(_) if !near(before.size, now.size) => {
                        prop_assert!(changed || is(held_to, now.size));
                    }
                    Step::Strength(_) if !near(before.strength, now.strength) => {
                        prop_assert!(changed || is(kept.strength, now.strength));
                    }
                    Step::Scale(_) | Step::Open if !touched.contains(&kept.name) => {
                        prop_assert!(!changed, "after {:?}", step);
                    }
                    _ => {}
                }
            }
        }

        // The file holds the brushes as they are kept, and an unchanged
        // brush is what its tile gives, but for what the application moved.
        let mut again = app_over(app.places.clone());
        again.palette_at_start();
        prop_assert_eq!(&again.studio.presets.list, &app.studio.presets.list);
        if let Some(before) = told(&app).filter(|now| !now.taken.changed) {
            studio(&mut app, StudioMessage::PresetChosen(before.taken.at));
            let now = told(&app).expect("the brush of the tile");
            let (size, strength) = (near(before.size, now.size), near(before.strength, now.strength));
            prop_assert!(moved.0 || size, "{} by its tile {}", before.size, now.size);
            prop_assert!(moved.1 || strength, "{} by its tile {}", before.strength, now.strength);
        }
    }
}
