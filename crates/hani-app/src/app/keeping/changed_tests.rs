// SPDX-License-Identifier: AGPL-3.0-only

//! What *Save* writes of the size and the strength, and which kept brush
//! the heading names: by the application's messages. Issues 819 and 325.

use super::super::Insert;
use super::super::presets::Presets;
use super::super::test_support::app_of_its_own;
use super::*;
use crate::message::{AddMessage, Rail};
use hani_core::BrushKind;
use hani_core::brush::alpha::BuiltIn;
use hani_core::brush::compound::Actions;
use hani_core::solid::Form;

fn update(app: &mut Hani, message: Message) {
    drop(app.update(message));
}

fn studio(app: &mut Hani, message: StudioMessage) {
    update(app, Message::Studio(message));
}

fn at(app: &Hani, name: &str) -> usize {
    let palette = app.studio.presets.palette();
    let at = palette.iter().position(|(preset, _)| preset.name == name);
    at.unwrap_or_else(|| panic!("no brush called {name}"))
}

fn choose(app: &mut Hani, name: &str) {
    let at = at(app, name);
    studio(app, StudioMessage::PresetChosen(at));
}

fn size(app: &mut Hani, size: f32) {
    update(app, Message::BrushRadiusChanged(size));
}

fn save(app: &mut Hani) {
    update(app, Message::Keep(KeepMessage::Save));
}

fn save_as(app: &mut Hani, name: &str) {
    update(app, Message::Keep(KeepMessage::SaveAsOpened));
    update(app, Message::Keep(KeepMessage::SaveAsNamed(name.to_string())));
    update(app, Message::Keep(KeepMessage::SaveAsKept));
    assert_eq!(app.status, format!("brush kept: {name}"));
}

/// The size and the strength the palette's brush says.
fn says(app: &Hani, name: &str) -> (Option<f32>, Option<f32>) {
    let palette = app.studio.presets.palette();
    let preset = palette[at(app, name)].0;
    (preset.size_mm, preset.strength)
}

/// What *Save* would write over, as the row and the heading have it: they
/// agree always, which is checked here.
fn save_over(app: &Hani) -> Option<String> {
    let from = app.changed_from().map(|(_, from, _)| from.name);
    let heading = app.live_brush_name();
    match &from {
        Some(name) => assert_eq!(heading, format!("{}, CHANGED", name.to_uppercase())),
        None => assert!(!heading.ends_with("CHANGED"), "{heading}, and Save is greyed"),
    }
    from
}

/// The ticket's own road: Clay's size changed, Save, another brush, Clay
/// again. On `main` Save was greyed, and beside another change it left the
/// size out.
#[test]
fn save_gives_clay_the_size_and_the_strength_set_since_it_was_taken_up() {
    let mut app = app_of_its_own();
    choose(&mut app, "Clay");
    assert_eq!(save_over(&app), None);
    size(&mut app, 4.5);
    assert_eq!(save_over(&app).as_deref(), Some("Clay"));
    assert_eq!(app.lit(), Some(at(&app, "Clay")), "Clay at another size is off the grid");
    save(&mut app);
    assert_eq!(app.status, "brush saved: Clay");
    assert_eq!(says(&app, "Clay"), (Some(4.5), None), "only the size was changed");
    assert_eq!(save_over(&app), None, "saved, and still changed");
    assert_eq!(Presets::load(&app.places), app.studio.presets, "not so on the disk");

    choose(&mut app, "Draw");
    size(&mut app, 2.0);
    update(&mut app, Message::BrushKindChanged(BrushKind::Clay));
    size(&mut app, 1.0);
    choose(&mut app, "Clay");
    assert_eq!(app.brush.radius, 4.5);

    update(&mut app, Message::BrushStrengthChanged(0.37));
    studio(&mut app, StudioMessage::LazyChanged(8.0));
    save(&mut app);
    assert_eq!(says(&app, "Clay"), (Some(4.5), Some(0.37)));

    // Forgotten, the first is back, and says neither: at the size in hand,
    // and not changed by it.
    studio(&mut app, StudioMessage::LazyChanged(0.0));
    save(&mut app);
    let clay = at(&app, "Clay");
    studio(&mut app, StudioMessage::PresetRemoved(clay));
    assert_eq!(app.status, "Clay is back as it came");
    assert_eq!(says(&app, "Clay"), (None, None));
    assert_eq!(save_over(&app), None);
}

/// A size changed and changed back is not changed, nor is one stepped up by
/// a key and down again, and another change saved leaves it out.
#[test]
fn a_size_changed_and_changed_back_is_not_saved() {
    let mut app = app_of_its_own();
    choose(&mut app, "Clay");
    let (radius, strength) = (app.brush.radius, app.brush.strength);
    size(&mut app, 7.0);
    update(&mut app, Message::BrushStrengthChanged(strength / 2.0));
    size(&mut app, radius);
    update(&mut app, Message::BrushStrengthChanged(strength));
    assert_eq!(save_over(&app), None);
    let status = app.status.clone();
    save(&mut app);
    assert_eq!((app.status.clone(), says(&app, "Clay")), (status, (None, None)));
    studio(&mut app, StudioMessage::LazyChanged(8.0));
    save(&mut app);
    assert_eq!(says(&app, "Clay"), (None, None));
    // By the keys, up and down again, from sizes that do not come back to
    // the bit.
    studio(&mut app, StudioMessage::LazyChanged(0.0));
    let mut drifted = 0;
    for quarters in 4..32 {
        let from = quarters as f32 / 4.0;
        size(&mut app, from);
        choose(&mut app, "Layer");
        update(&mut app, Message::BrushRadiusScaled(1.1));
        assert_eq!(save_over(&app).as_deref(), Some("Layer"), "{from} mm, up");
        update(&mut app, Message::BrushRadiusScaled(1.0 / 1.1));
        drifted += usize::from(app.brush.radius != from);
        assert_eq!(save_over(&app), None, "{from} mm, up and down");
    }
    assert!(drifted > 0, "every size came back to the bit");
}

/// A size left by another brush of the same tool, or set before the brush
/// was taken up, is the size in hand and no change of the brush.
#[test]
fn a_size_set_before_a_brush_was_taken_up_is_not_its_change() {
    let mut app = app_of_its_own();
    size(&mut app, 6.0);
    assert_eq!(save_over(&app).as_deref(), Some("Draw"), "the brush of a start is Draw");
    choose(&mut app, "Layer");
    assert_eq!((app.brush.radius, save_over(&app)), (6.0, None));
    // Inflate's own size, set before Clay was taken up and made of
    // Inflate's family.
    choose(&mut app, "Inflate");
    size(&mut app, 2.5);
    choose(&mut app, "Clay");
    let puff = Actions { inflate: 0.75, smooth: 0.25, ..Actions::default() };
    studio(&mut app, StudioMessage::ActionsChosen(puff));
    assert_eq!(app.brush.radius, 2.5);
    save(&mut app);
    assert_eq!(says(&app, "Clay"), (None, None));
    // And set after it, it is Clay's.
    size(&mut app, 3.5);
    save(&mut app);
    assert_eq!(says(&app, "Clay"), (Some(3.5), None));
}

/// A visit to Paint, to Move and to a part leaves a changed size changed,
/// and what is set in Paint is not Clay's.
#[test]
fn a_changed_size_is_still_changed_after_another_workspace_and_tool() {
    type Road = fn(&mut Hani);
    let roads: [(&str, Road); 4] = [
        ("Paint", |app| {
            update(app, Message::WorkspaceChosen(Workspace::Paint));
            size(app, 1.5);
            update(app, Message::BrushStrengthChanged(0.11));
            update(app, Message::WorkspaceChosen(Workspace::Sculpt));
        }),
        ("Move", |app| {
            update(app, Message::RailChosen(Rail::Move));
            size(app, 9.0);
            update(app, Message::RailChosen(Rail::Brush));
        }),
        ("the mask", |app| {
            update(app, Message::RailChosen(Rail::Mask));
            size(app, 9.0);
            update(app, Message::BrushStrengthChanged(0.2));
            assert_eq!(app.changed_from().map(|(at, ..)| at), None, "the mask is no brush");
            update(app, Message::RailChosen(Rail::Brush));
        }),
        ("a cable", |app| {
            update(app, Message::Add(AddMessage::Chosen(Some(Insert::Laid))));
            size(app, 0.8);
            update(app, Message::Add(AddMessage::Chosen(None)));
        }),
    ];
    for (road, go) in roads {
        for changed in [true, false] {
            let mut app = app_of_its_own();
            app.welcome = false;
            choose(&mut app, "Clay");
            if changed {
                size(&mut app, 4.5);
            }
            go(&mut app);
            assert_eq!(save_over(&app).is_some(), changed, "{road}");
            save(&mut app);
            assert_eq!(says(&app, "Clay"), (changed.then_some(4.5), None), "{road}");
        }
    }
}

/// What the application does to the size is not the person's change: the
/// model scaled scales it, and a file opened sets it.
#[test]
fn a_size_the_application_set_is_not_a_change() {
    let mut app = app_of_its_own();
    choose(&mut app, "Clay");
    let before = app.brush.radius;
    app.set_working_size(120.0);
    assert_ne!(app.brush.radius, before, "the size did not scale with the model");
    assert_eq!(save_over(&app), None, "scaled");
    size(&mut app, 3.0);
    app.set_working_size(60.0);
    assert_eq!(save_over(&app).as_deref(), Some("Clay"), "changed, and then scaled");

    let path = app.places.data_file("opened.hani").expect("a data directory");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    size(&mut app, 5.0);
    app.save_project(&path);
    choose(&mut app, "Clay");
    size(&mut app, 2.0);
    choose(&mut app, "Clay");
    update(&mut app, Message::OpenRecent(path));
    assert!(app.status.starts_with("opened"), "{}", app.status);
    assert_eq!((app.brush.radius, save_over(&app)), (5.0, None), "a file opened");
}

/// A brush bigger than the document allows comes up at what it allows,
/// which is no change, and another change saved leaves its size be.
#[test]
fn a_size_held_down_by_the_document_is_not_written_over() {
    let mut app = app_of_its_own();
    let file = ("big.brush".to_string(), "Big = brush:Clay, size:90\n".to_string());
    studio(&mut app, StudioMessage::BrushImported(Some(vec![Ok(file)])));
    choose(&mut app, "Big");
    assert!(app.brush.radius < 90.0, "the document allows it: {}", app.brush.radius);
    assert_eq!(save_over(&app), None);
    assert_eq!(app.lit(), Some(at(&app, "Big")));
    studio(&mut app, StudioMessage::LazyChanged(8.0));
    save(&mut app);
    assert_eq!(says(&app, "Big"), (Some(90.0), None));
    size(&mut app, 4.0);
    save(&mut app);
    assert_eq!(says(&app, "Big"), (Some(4.0), None));
}

/// Revert puts back the size and the strength the brush was taken up at,
/// where it says none of its own, also from another family.
#[test]
fn revert_puts_back_the_numbers_the_brush_was_taken_up_at() {
    for made_another in [false, true] {
        let mut app = app_of_its_own();
        choose(&mut app, "Clay");
        let (radius, strength) = (app.brush.radius, app.brush.strength);
        size(&mut app, 7.0);
        update(&mut app, Message::BrushStrengthChanged(strength / 2.0));
        if made_another {
            studio(
                &mut app,
                StudioMessage::ActionsChosen(Actions { inflate: 1.0, ..Actions::default() }),
            );
            assert_ne!(app.brush.kind, BrushKind::Clay);
        }
        update(&mut app, Message::Keep(KeepMessage::Revert));
        assert_eq!(app.status, "brush back as it was kept: Clay");
        assert_eq!(app.brush.kind, BrushKind::Clay);
        assert_eq!((app.brush.radius, app.brush.strength), (radius, strength));
        assert_eq!(save_over(&app), None);
    }
}

/// A brush of one's own that differs from Draw in its size alone, changed:
/// on `main` it became Draw, lit and named so, and Save was greyed. And
/// Draw taken up at that brush's size is Draw.
#[test]
fn a_brush_kept_for_its_size_is_not_taken_for_the_one_it_came_from() {
    let mut app = app_of_its_own();
    choose(&mut app, "Draw");
    size(&mut app, 5.0);
    save_as(&mut app, "Big draw");
    choose(&mut app, "Draw");
    assert_eq!(app.brush.radius, 5.0, "Draw takes up the size in hand");
    assert_eq!((app.live_brush_name(), app.lit()), ("DRAW".to_string(), Some(at(&app, "Draw"))));

    choose(&mut app, "Big draw");
    size(&mut app, 6.0);
    assert_eq!(save_over(&app).as_deref(), Some("Big draw"));
    assert_eq!(app.lit(), None);
    save(&mut app);
    assert_eq!(says(&app, "Big draw").0, Some(6.0));
    assert_eq!(says(&app, "Draw"), (None, None));
}

/// The two roads of issue 325: a ball brush of one's own with a cable, and
/// Draw with Stamp turned on. The heading says the brush Save goes over,
/// also where what is in hand is the same as another of the palette.
#[test]
fn the_heading_names_the_brush_save_goes_over() {
    let mut app = app_of_its_own();
    choose(&mut app, "Draw");
    studio(&mut app, StudioMessage::StampChosen(BuiltIn::Rivet));
    studio(&mut app, StudioMessage::StampToggled(true));
    assert_eq!(app.live_brush_name(), "DRAW, CHANGED");
    assert_eq!(app.lit(), None);
    save(&mut app);
    assert_eq!(app.status, "brush saved: Draw");
    assert_eq!(app.live_brush_name(), "DRAW");

    let file = ("mine.brush".to_string(), "Mine = add:Models, model:Ball\n".to_string());
    studio(&mut app, StudioMessage::BrushImported(Some(vec![Ok(file)])));
    choose(&mut app, "Mine");
    assert_eq!(app.live_brush_name(), "MINE");
    let a_box = Insert::Shape(Form::Box);
    update(&mut app, Message::Add(AddMessage::Chosen(Some(a_box))));
    assert_eq!(save_over(&app).as_deref(), Some("Mine"));
}
