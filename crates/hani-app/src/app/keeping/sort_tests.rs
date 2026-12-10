// SPDX-License-Identifier: AGPL-3.0-only

//! Save never writes a kept brush over with a brush of another sort.
//! Issue 297.
//!
//! `Presets::write` is inert under `cfg(test)`, so what Save would write
//! is read from where it puts it first: the user's own list
//! (`studio.presets.list`), which is what the palette shows and what is
//! written, one file a brush, outside the tests.

use proptest::prelude::*;

use super::*;
use crate::app::Insert;
use crate::message::{AddMessage, Rail, StudioMessage, Workspace};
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
    update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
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
    update(&mut app, Message::WorkspaceChosen(Workspace::Sculpt));
    choose(&mut app, "Draw");
    assert!(!app.inserting(), "Draw adds");
}

/// Save as new stays for a part in hand, and keeps it under a name of
/// its own, which Save then writes over as it should.
#[test]
fn a_part_placed_in_transform_is_kept_by_save_as_new() {
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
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
        update(&mut app, Message::WorkspaceChosen(workspace));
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
        update(&mut app, Message::WorkspaceChosen(workspace));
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

/// A step of the property test below.
#[derive(Debug, Clone)]
enum Step {
    /// A palette brush, by its place, taken modulo the palette's length.
    Choose(usize),
    /// One of [`parts`], or nothing.
    Part(usize),
    Workspace(Workspace),
    Rail(Rail),
    /// A brush on the field made of something else.
    Change,
    Lift(f32),
    Save,
}

/// The parts ADD can take up, and none.
fn parts(app: &Hani) -> Vec<Option<Insert>> {
    let (stud, _) = kept(app, "Stud");
    let Some(super::super::adding::Kind::Map(map)) = stud.add.map(|setup| setup.what) else {
        panic!("Stud is not a map");
    };
    vec![
        None,
        Some(Insert::Shape(Form::Ball)),
        Some(Insert::Shape(Form::Box)),
        Some(Insert::Laid),
        Some(Insert::Hung),
        Some(Insert::Map(map)),
    ]
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        (0..64usize).prop_map(Step::Choose),
        (0..6usize).prop_map(Step::Part),
        prop_oneof![
            Just(Workspace::Sculpt),
            Just(Workspace::Transform),
            Just(Workspace::Paint),
            Just(Workspace::Print),
        ]
        .prop_map(Step::Workspace),
        prop_oneof![
            Just(Rail::Place),
            Just(Rail::Transform),
            Just(Rail::Brush),
            Just(Rail::Paint),
            Just(Rail::Move),
        ]
        .prop_map(Step::Rail),
        Just(Step::Change),
        (-1.0..1.0f32).prop_map(Step::Lift),
        Just(Step::Save),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    /// Whatever is chosen, taken up, put away, changed and saved, in
    /// whichever mode: Save is offered only over a brush of the sort in
    /// hand, and no brush on the palette ends of another sort than it
    /// began.
    #[test]
    fn no_save_changes_what_a_kept_brush_does(
        steps in proptest::collection::vec(step(), 1..24)
    ) {
        let mut app = app();
        let parts = parts(&app);
        let sorts: Vec<(String, Sort)> = app
            .studio
            .presets
            .palette()
            .iter()
            .map(|(preset, _)| (preset.name.clone(), Sort::of(preset)))
            .collect();
        for step in steps {
            let message = match step.clone() {
                Step::Choose(at) => {
                    Message::Studio(StudioMessage::PresetChosen(at % sorts.len()))
                }
                Step::Part(which) => Message::Add(AddMessage::Chosen(parts[which])),
                Step::Workspace(workspace) => Message::WorkspaceChosen(workspace),
                Step::Rail(rail) => Message::RailChosen(rail),
                Step::Change => {
                    change(&mut app);
                    continue;
                }
                Step::Lift(lift) => Message::Add(AddMessage::LiftChanged(lift)),
                Step::Save => Message::Keep(KeepMessage::Save),
            };
            update(&mut app, message);
            let now = app.preset_now(String::new());
            if let Some((_, from, _)) = app.changed_from() {
                prop_assert_eq!(
                    Sort::of(&from),
                    Sort::of(&now),
                    "after {:?}, Save offered over {}",
                    step,
                    from.name
                );
            }
            for (name, sort) in &sorts {
                let (preset, _) = kept(&app, name);
                prop_assert_eq!(Sort::of(&preset), *sort, "after {:?}, {} changed sort", step, name);
            }
        }
    }
}
