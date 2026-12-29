// SPDX-License-Identifier: AGPL-3.0-only

//! What *Save* writes of a size and a strength, and what is said of the
//! brush in hand, held to one rule over any road a person takes.
//!
//! Three rounds of the review of pull request 826 each found a road on
//! which a number was written that was not in hand, or was in hand and not
//! told. The third found it by a random walk, which this is.

use proptest::prelude::*;

use hani_core::brush::compound::Actions;
use hani_core::solid::Form;

use super::super::Insert;
use super::super::test_support::{app_of_its_own_over, app_over};
use super::*;
use crate::message::{AddMessage, Rail};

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
        Step::Size(size) => update(app, Message::BrushRadiusChanged(size)),
        Step::Strength(strength) => update(app, Message::BrushStrengthChanged(strength)),
        Step::Choose(name) => choose(app, name),
        Step::ChooseOwn => {
            let own = app.studio.presets.list.iter().rev().find(|held| held.name.contains("Own"));
            if let Some(name) = own.map(|held| held.name.clone()) {
                choose(app, &name);
            }
        }
        Step::Family(kind) => update(app, Message::BrushKindChanged(kind)),
        Step::Effect(actions) => studio(app, StudioMessage::ActionsChosen(actions)),
        Step::Stamp(on) => studio(app, StudioMessage::StampToggled(on)),
        Step::Along(along) => studio(app, StudioMessage::StampAlongChanged(along)),
        Step::Lead(lead) => studio(app, StudioMessage::LazyChanged(lead)),
        Step::Part(part) => update(app, Message::Add(AddMessage::Chosen(part))),
        Step::Rail(rail) => update(app, Message::RailChosen(rail)),
        Step::Workspace(workspace) => update(app, Message::WorkspaceChosen(workspace)),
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
        Step::Open => update(app, Message::OpenRecent(file.to_path_buf())),
        Step::Restart => {
            *app = app_over(app.places.clone());
            app.welcome = false;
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
        app.welcome = false;
        let file = app.places.data_file("walk.hani").expect("a data directory");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        app.save_project(&file);
        // Whether the application has moved the sizes, and the strengths,
        // and the brushes a person has set one of since: by the kept
        // brush's name, since Move's and the mask's are other numbers, and
        // with what it was, since one put back to that is not changed. A
        // change of what a brush does may bring out a number that no
        // person has set.
        let mut moved = (false, false);
        let mut by_hand: [Vec<(String, f32)>; 2] = Default::default();
        // And those set at all since they were taken up or kept: scaled, one
        // may come by chance to what the kept brush says, and leave it.
        let mut touched: Vec<String> = Vec::new();
        for step in steps {
            let before = told(&app);
            take(&mut app, step, &file);
            let name = before.as_ref().map(|was| was.taken.preset.name.clone());
            let was = |number: fn(&Told) -> f32| name.clone().zip(before.as_ref().map(number));
            if matches!(step, Step::Size(_) | Step::Strength(_)) {
                touched.extend(name.clone());
            }
            match step {
                Step::Scale(_) => {
                    moved.0 = true;
                    by_hand[0].clear();
                }
                Step::Open => {
                    moved = (true, true);
                    by_hand = Default::default();
                }
                Step::Size(_) => by_hand[0].extend(was(|was| was.size)),
                Step::Strength(_) => by_hand[1].extend(was(|was| was.strength)),
                Step::Effect(_) | Step::Stamp(_) | Step::Along(_) | Step::Part(_) => {
                    by_hand = Default::default();
                }
                Step::Restart => moved = (false, false),
                _ => {}
            }
            let Some(now) = told(&app) else {
                continue;
            };
            let (kept, saved) = (&now.taken.preset, &now.taken.saved);
            // The first of them, which is what it was.
            let set = |number: usize, now: f32| {
                let was = by_hand[number].iter().find(|(name, _)| *name == kept.name);
                was.is_some_and(|(_, was)| !near(*was, now))
            };
            written_is_in_hand(kept.size_mm, saved.size_mm, now.size, moved.0 && !set(0, now.size))?;
            written_is_in_hand(kept.strength, saved.strength, now.strength, moved.1 && !set(1, now.strength))?;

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

            let status = app.status.as_str();
            let fresh = match step {
                Step::Choose(name) => kept.name == name,
                Step::Save => status.starts_with("brush saved"),
                Step::SaveAs => status.starts_with("brush kept"),
                Step::Revert => status.starts_with("brush back"),
                _ => false,
            };
            prop_assert!(!(fresh && changed), "changed after {:?}: {}", step, status);
            if fresh {
                touched.retain(|name| *name != kept.name);
            }
            let Some(before) = before.filter(|was| was.taken.preset == *kept) else {
                continue;
            };
            // Changed, but where it is put to what the kept brush says.
            let is = |said: Option<f32>, now: f32| said.is_some_and(|said| near(said, now));
            if !before.taken.changed {
                match step {
                    Step::Size(_) if !near(before.size, now.size) => {
                        prop_assert!(changed || is(kept.size_mm, now.size));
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
    }
}
