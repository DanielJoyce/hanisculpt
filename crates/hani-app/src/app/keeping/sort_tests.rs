// SPDX-License-Identifier: AGPL-3.0-only

//! Save never writes a kept brush over with a brush of another sort.
//! Issue 297.
//!
//! What Save writes is read from the user's own list
//! (`studio.presets.list`), which is what the palette shows and what is
//! written, one file a brush.

use proptest::prelude::*;

use super::super::maps::{self, MapOf};
use super::super::test_support::app_of_its_own;
use super::*;
use crate::app::{AddMessage, Insert, Rail, WorkspaceMessage};
use hani_core::brush::compound::Actions;
use hani_core::solid::Form;

fn update(app: &mut Hani, message: Message) {
    drop(app.update(message));
}

fn app() -> Hani {
    Hani::with_tablet(crate::tablet::Tablet::inert())
}

fn at(app: &Hani, name: &str) -> usize {
    app.studio
        .presets
        .palette()
        .iter()
        .position(|(preset, _)| preset.name == name)
        .expect("the brush is on the palette")
}

fn choose(app: &mut Hani, name: &str) {
    let at = at(app, name);
    update(app, Message::Studio(StudioMessage::PresetChosen(at)));
}

/// The palette's brush of this name, and where it is kept.
fn kept(app: &Hani, name: &str) -> (Preset, Place) {
    let palette = app.studio.presets.palette();
    let (preset, place) = palette[at(app, name)];
    (preset.clone(), place)
}

/// Whether the user's own list, which is what Save writes, holds one of
/// this name.
fn written(app: &Hani, name: &str) -> bool {
    app.studio.presets.list.iter().any(|preset| preset.name == name)
}

/// Something only a changed brush on the field does: what it is made of.
fn change(app: &mut Hani) {
    let actions = Actions { push: 0.4, inflate: 0.3, ..Actions::default() };
    update(app, Message::Studio(StudioMessage::ActionsChosen(actions)));
}

/// The ticket's own test: Transform, Place, Save, and the palette's Draw
/// is what it was. On `main` before the mend Save answered "brush saved:
/// Draw" and Draw added a ball from then on.
#[test]
fn a_part_placed_in_transform_is_not_saved_over_draw() {
    let mut app = app();
    let draw = kept(&app, "Draw");
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    update(&mut app, Message::RailChosen(Rail::Place));
    assert!(app.inserting(), "Place took nothing up");
    // What the bar's Save and Revert are pressable by.
    assert_eq!(
        app.changed_from().map(|(_, from, _)| from.name),
        None,
        "a part in hand was offered to be saved over a kept brush"
    );
    update(&mut app, Message::Keep(KeepMessage::Save));
    assert!(!app.status.starts_with("brush saved"), "{}", app.status);
    assert_eq!(kept(&app, "Draw"), draw, "Draw is not what it was");
    assert!(!written(&app, "Draw"), "Draw was written over");
    // And Draw, taken up in Sculpt, draws.
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    choose(&mut app, "Draw");
    assert!(!app.inserting(), "Draw adds");
}

/// Save as new stays for a part in hand, and keeps it under a name of
/// its own, which Save then writes over as it should.
#[test]
fn a_part_placed_in_transform_is_kept_by_save_as_new() {
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    update(&mut app, Message::RailChosen(Rail::Place));
    update(&mut app, Message::Keep(KeepMessage::SaveAsOpened));
    update(&mut app, Message::Keep(KeepMessage::SaveAsNamed("My ball".to_string())));
    update(&mut app, Message::Keep(KeepMessage::SaveAsKept));
    assert_eq!(app.status, "brush kept: My ball");
    let (mine, place) = kept(&app, "My ball");
    assert_eq!(place, Place::Own);
    assert_eq!(Sort::of(&mine), Sort::SetsDown);
    assert!(!written(&app, "Draw"), "Draw was written over");
}

/// The same by the other roads to it: a brush on the field taken up
/// first, from the palette, and then a part, by Place or from ADD.
#[test]
fn a_part_taken_up_over_a_brush_is_not_saved_over_it() {
    let ball = Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball))));
    let roads: [(&str, Workspace, Message); 3] = [
        ("Clay", Workspace::Transform, Message::RailChosen(Rail::Place)),
        ("Draw", Workspace::Sculpt, ball.clone()),
        ("Crease", Workspace::Transform, ball),
    ];
    for (name, workspace, part) in roads {
        let mut app = app();
        let before = kept(&app, name);
        choose(&mut app, name);
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(workspace)));
        update(&mut app, part);
        assert!(app.inserting(), "{name}: no part in hand");
        assert!(app.changed_from().is_none(), "{name}: Save offered over it");
        update(&mut app, Message::Keep(KeepMessage::Save));
        assert_eq!(kept(&app, name), before, "{name} is not what it was");
        assert!(!written(&app, name), "{name} was written over");
    }
}

/// The other way: an insert brush taken up and its part put away, and the
/// brush on the field under it changed. Save is not offered, and the
/// message refuses with a status line.
#[test]
fn a_brush_on_the_field_is_not_saved_over_an_insert_brush() {
    let mut app = app();
    let shapes = kept(&app, "Simple shapes");
    choose(&mut app, "Simple shapes");
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    change(&mut app);
    assert!(!app.inserting());
    assert!(app.changed_from().is_none(), "Save offered over an insert brush");
    update(&mut app, Message::Keep(KeepMessage::Save));
    assert_eq!(app.status, "not saved: Simple shapes is another kind of brush");
    assert_eq!(kept(&app, "Simple shapes"), shapes);
    assert!(!written(&app, "Simple shapes"));
}

/// What must go on working: an insert brush taken up from the palette,
/// changed, and saved, is written over with its change.
#[test]
fn an_insert_brush_changed_is_saved_over_itself() {
    for workspace in [Workspace::Sculpt, Workspace::Transform] {
        let mut app = app();
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(workspace)));
        choose(&mut app, "Simple shapes");
        let lift = app.inserts.lift;
        update(&mut app, Message::Add(AddMessage::LiftChanged(lift + 0.25)));
        let (_, from, _) = app.changed_from().expect("the change was not seen");
        assert_eq!(from.name, "Simple shapes", "{workspace:?}");
        update(&mut app, Message::Keep(KeepMessage::Save));
        assert_eq!(app.status, "brush saved: Simple shapes", "{workspace:?}");
        let (saved, place) = kept(&app, "Simple shapes");
        assert_eq!(place, Place::Changed, "{workspace:?}");
        assert_eq!(saved.add.map(|setup| setup.lift), Some(lift + 0.25), "{workspace:?}");
        assert_eq!(Sort::of(&saved), Sort::SetsDown);
        assert!(app.changed_from().is_none(), "{workspace:?}: saved, it is still changed");
    }
}

/// The map Stud presses.
fn stud(app: &Hani) -> Insert {
    let (stud, _) = kept(app, "Stud");
    let Some(super::super::adding::Kind::Map(map)) = stud.add.map(|setup| setup.what) else {
        panic!("Stud is not a map");
    };
    Insert::Map(map)
}

/// A brush that adds, with a part of another sort chosen in ADD: not
/// saved over, by the bar or by the message. Each sort of part against
/// each sort of brush that adds, so that two sorts made one are seen
/// here, and not only by `Sort::of` read back (the review of pull
/// request 324 folded cables, and then maps, in with shapes, and nothing
/// failed).
///
/// A map that comes with the application, chosen in ADD, is its own
/// palette brush unchanged (Stud's map in hand is Stud, lit), and nothing
/// in ADD changes it, so a map stands only as the brush taken up here. One
/// the user took in has no palette brush of its own, and is the next test.
#[test]
fn a_brush_that_adds_is_not_saved_over_with_a_part_of_another_sort() {
    let pairs: [(&str, Insert); 6] = [
        ("Simple shapes", Insert::Laid),
        ("Simple shapes", Insert::Hung),
        ("Stud", Insert::Shape(Form::Ball)),
        ("Stud", Insert::Laid),
        ("Cable", Insert::Shape(Form::Ball)),
        ("Hung cable", Insert::Shape(Form::Box)),
    ];
    for (name, part) in pairs {
        let part = Some(part);
        let mut app = app();
        let before = kept(&app, name);
        choose(&mut app, name);
        update(&mut app, Message::Add(AddMessage::Chosen(part)));
        assert_eq!(app.inserts.what, part, "{name}: {part:?} not in hand");
        assert!(app.changed_from().is_none(), "{name}: Save offered with {part:?}");
        update(&mut app, Message::Keep(KeepMessage::Save));
        assert_eq!(
            app.status,
            format!("not saved: {name} is another kind of brush"),
            "{name} with {part:?}"
        );
        assert_eq!(kept(&app, name), before, "{name} with {part:?} is not what it was");
        assert!(!written(&app, name), "{name} with {part:?} was written over");
    }
}

/// A map the user took in, which no palette brush is. Made once a test and
/// not once a case: made for each it was nine tenths of what
/// [`no_save_changes_what_a_kept_brush_does`] took (7.4 s of 8.2, by a
/// clock round it).
fn users_map() -> Insert {
    thread_local! {
        static DOME: Insert = {
            let dome = maps::tests::exr_of(17, 17, |x, y| {
                let (u, v) = (x as f32 / 8.0 - 1.0, y as f32 / 8.0 - 1.0);
                (0.0, 0.0, 0.3 * (1.0 - (u * u + v * v) / 0.5).max(0.0))
            });
            let name = maps::take_in("issue 326 dome.exr", &dome).expect("a map taken in");
            Insert::Map(MapOf::Named(name))
        };
    }
    DOME.with(|dome| *dome)
}

/// A map the user took in, chosen in MAPS over a brush of another sort: it
/// is no palette brush, so it is a changed one, and is not saved over the
/// brush it was chosen over. Over a brush that presses a map it is.
#[test]
fn a_map_taken_in_is_saved_over_a_brush_that_presses_a_map_and_no_other() {
    let map = users_map();
    for name in ["Draw", "Simple shapes", "Cable", "Hung cable"] {
        let mut app = app_of_its_own();
        let before = kept(&app, name);
        choose(&mut app, name);
        update(&mut app, Message::Add(AddMessage::Chosen(Some(map))));
        assert_eq!(app.inserts.what, Some(map), "{name}: {}", app.status);
        assert!(app.changed_from().is_none(), "{name}: Save offered with a map in hand");
        update(&mut app, Message::Keep(KeepMessage::Save));
        assert_eq!(app.status, format!("not saved: {name} is another kind of brush"));
        assert_eq!(kept(&app, name), before, "{name} is not what it was");
        assert!(!written(&app, name), "{name} was written over");
    }
    let mut app = app_of_its_own();
    choose(&mut app, "Stud");
    update(&mut app, Message::Add(AddMessage::Chosen(Some(map))));
    update(&mut app, Message::Keep(KeepMessage::Save));
    assert_eq!(app.status, "brush saved: Stud");
    assert_eq!(does(&kept(&app, "Stud").0), "presses a map");
}

/// Revert writes nothing, and takes up the brush a part was taken up over,
/// of whatever sort, as it did before Save was mended.
#[test]
fn revert_takes_up_the_brush_a_part_was_taken_up_over() {
    let mut app = app();
    choose(&mut app, "Clay");
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
    assert!(app.inserting());
    update(&mut app, Message::Keep(KeepMessage::Revert));
    assert_eq!(app.status, "brush back as it was kept: Clay");
    assert!(!app.inserting(), "the ball is still in hand");
    assert_eq!(app.lit_name().as_deref(), Some("Clay"));

    let mut app = self::app();
    choose(&mut app, "Simple shapes");
    let shapes = app.inserts.what;
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Laid))));
    update(&mut app, Message::Keep(KeepMessage::Revert));
    assert_eq!(app.status, "brush back as it was kept: Simple shapes");
    assert_eq!(app.inserts.what, shapes);
    assert_eq!(app.lit_name().as_deref(), Some("Simple shapes"));
}

/// Save as new names a part taken up over a brush of another sort for
/// itself, with the first number no brush has.
#[test]
fn save_as_new_names_a_part_for_itself() {
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    update(&mut app, Message::RailChosen(Rail::Place));
    assert_eq!(app.inserts.what, Some(Insert::Shape(Form::Ball)));
    update(&mut app, Message::Keep(KeepMessage::SaveAsOpened));
    assert_eq!(app.kept_as.naming.as_deref(), Some("Ball 2"));
    update(&mut app, Message::Keep(KeepMessage::SaveAsKept));
    assert_eq!(app.status, "brush kept: Ball 2");
    // Ball 2 is taken: the next is 3. Draw taken up and Place again, and
    // changed, so that it is not Ball 2 in hand.
    choose(&mut app, "Draw");
    update(&mut app, Message::RailChosen(Rail::Place));
    let lift = app.inserts.lift;
    update(&mut app, Message::Add(AddMessage::LiftChanged(lift + 0.25)));
    assert_eq!(app.lit_name(), None);
    update(&mut app, Message::Keep(KeepMessage::SaveAsOpened));
    assert_eq!(app.kept_as.naming.as_deref(), Some("Ball 3"));

    let mut app = self::app();
    choose(&mut app, "Stud");
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Hung))));
    update(&mut app, Message::Keep(KeepMessage::SaveAsOpened));
    assert_eq!(app.kept_as.naming.as_deref(), Some("Hung cable 2"));
}

/// What a brush does, written out here and not read from `Sort::of`, so
/// that two sorts made one there are still told apart by the property
/// test below.
fn does(preset: &Preset) -> &'static str {
    use super::super::adding::Kind;
    match preset.add.map(|setup| setup.what) {
        None if preset.kind == BrushKind::Move => "moves",
        None if preset.kind == BrushKind::Paint => "paints",
        None => "strokes",
        Some(Kind::Shape(_) | Kind::Model(_) | Kind::Nothing) => "sets down",
        Some(Kind::Laid | Kind::Hung) => "lays a cable",
        Some(Kind::Map(_)) => "presses a map",
        Some(Kind::Body) => "copies a body",
    }
}

/// A step of the property test below.
#[derive(Debug, Clone)]
enum Step {
    /// A palette brush, by its place, taken modulo the palette's length.
    Choose(usize),
    /// One of [`ADDERS`]: a brush of each sort that adds, drawn oftener
    /// than its place on the palette would have it, so that a map brush
    /// with a cable chosen over it comes up in most runs and not in few.
    ChooseAdder(usize),
    /// One of [`parts`], or nothing.
    Part(usize),
    Workspace(Workspace),
    Rail(Rail),
    /// A brush on the field made of something else.
    Change,
    Lift(f32),
    Save,
    /// Kept as a new brush, by one road or the other, under the name that
    /// is suggested.
    KeepSuggested(bool),
    /// The same under the name of the palette's brush at a place, taken
    /// modulo its length, typed as it is or in capitals.
    KeepOver {
        bar: bool,
        at: usize,
        capitals: bool,
    },
}

/// A palette brush of each sort that adds.
const ADDERS: [&str; 4] = ["Simple shapes", "Stud", "Cable", "Hung cable"];

/// Keep the brush in hand as a new one called `name`: by *Save as new* in
/// the bar, or by *Keep* in the block that adds a brush.
fn keep_as(app: &mut Hani, bar: bool, name: String) {
    if bar {
        update(app, Message::Keep(KeepMessage::SaveAsOpened));
        update(app, Message::Keep(KeepMessage::SaveAsNamed(name)));
        update(app, Message::Keep(KeepMessage::SaveAsKept));
        update(app, Message::Keep(KeepMessage::SaveAsClosed));
    } else {
        update(app, Message::Studio(StudioMessage::PresetNamed(name)));
        update(app, Message::Studio(StudioMessage::PresetSaved));
    }
}

/// The parts ADD can take up, and none.
fn parts(app: &Hani) -> Vec<Option<Insert>> {
    vec![
        None,
        Some(Insert::Shape(Form::Ball)),
        Some(Insert::Shape(Form::Box)),
        Some(Insert::Laid),
        Some(Insert::Hung),
        Some(stud(app)),
        Some(users_map()),
    ]
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        2 => (0..64usize).prop_map(Step::Choose),
        4 => (0..ADDERS.len()).prop_map(Step::ChooseAdder),
        5 => (0..7usize).prop_map(Step::Part),
        1 => prop_oneof![
            Just(Workspace::Sculpt),
            Just(Workspace::Transform),
            Just(Workspace::Paint),
            Just(Workspace::Print),
        ]
        .prop_map(Step::Workspace),
        1 => prop_oneof![
            Just(Rail::Place),
            Just(Rail::Transform),
            Just(Rail::Brush),
            Just(Rail::Paint),
            Just(Rail::Move),
        ]
        .prop_map(Step::Rail),
        1 => Just(Step::Change),
        1 => (-1.0..1.0f32).prop_map(Step::Lift),
        2 => Just(Step::Save),
        1 => any::<bool>().prop_map(Step::KeepSuggested),
        2 => (any::<bool>(), 0..64usize, any::<bool>())
            .prop_map(|(bar, at, capitals)| Step::KeepOver { bar, at, capitals }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    /// Whatever is chosen, taken up, put away, changed, saved and kept as
    /// new, in whichever mode: Save is offered only over a brush of the
    /// sort in hand, no brush on the palette ends of another sort than it
    /// began, and nothing but Save changes one that is there (issue 326).
    #[test]
    fn no_save_changes_what_a_kept_brush_does(
        steps in proptest::collection::vec(step(), 1..32)
    ) {
        let mut app = app_of_its_own();
        let parts = parts(&app);
        for step in steps {
            let before: Vec<(Preset, Place)> = app
                .studio
                .presets
                .palette()
                .iter()
                .map(|(preset, place)| ((*preset).clone(), *place))
                .collect();
            let message = match step.clone() {
                Step::Choose(at) => {
                    Message::Studio(StudioMessage::PresetChosen(at % before.len()))
                }
                Step::ChooseAdder(which) => {
                    Message::Studio(StudioMessage::PresetChosen(at(&app, ADDERS[which])))
                }
                Step::Part(which) => Message::Add(AddMessage::Chosen(parts[which])),
                Step::Workspace(workspace) => Message::Workspace(WorkspaceMessage::Chosen(workspace)),
                Step::Rail(rail) => Message::RailChosen(rail),
                Step::Change => {
                    change(&mut app);
                    continue;
                }
                Step::Lift(lift) => Message::Add(AddMessage::LiftChanged(lift)),
                Step::Save => Message::Keep(KeepMessage::Save),
                Step::KeepSuggested(bar) => {
                    update(&mut app, Message::Keep(KeepMessage::SaveAsOpened));
                    let name = app.kept_as.naming.clone().unwrap_or_default();
                    keep_as(&mut app, bar, name);
                    Message::Keep(KeepMessage::SaveAsClosed)
                }
                Step::KeepOver { bar, at, capitals } => {
                    let name = &before[at % before.len()].0.name;
                    let typed = if capitals { name.to_uppercase() } else { name.clone() };
                    keep_as(&mut app, bar, typed);
                    let refused = if app.keeps_here() {
                        format!("there is a brush called {name} already")
                    } else {
                        "a brush kept in Transform is one that adds".to_string()
                    };
                    prop_assert_eq!(&app.status, &refused);
                    Message::Keep(KeepMessage::SaveAsClosed)
                }
            };
            update(&mut app, message);
            let now = app.preset_now(String::new());
            if let Some((_, from, _)) = app.changed_from() {
                prop_assert_eq!(
                    does(&from),
                    does(&now),
                    "after {:?}, Save offered over {}",
                    step,
                    from.name
                );
            }
            for (was, place) in &before {
                let name = &was.name;
                let (preset, now) = kept(&app, name);
                prop_assert_eq!(does(&preset), does(was), "after {:?}, {} changed", step, name);
                if !matches!(step, Step::Save) {
                    prop_assert_eq!(&preset, was, "after {:?}, {} was written over", step, name);
                    prop_assert_eq!(now, *place, "after {:?}, {} was written over", step, name);
                }
            }
        }
    }
}
