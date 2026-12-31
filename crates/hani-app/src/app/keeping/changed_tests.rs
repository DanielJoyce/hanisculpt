// SPDX-License-Identifier: AGPL-3.0-only

//! What *Save* writes of the size and the strength, and which kept brush
//! the heading names: by the application's messages. Issues 819 and 325.

use super::super::Insert;
use super::super::presets::Presets;
use super::super::test_support::{app_of_its_own, app_over, resampled_to};
use super::*;
use crate::app::{AddMessage, BrushMessage, DocumentMessage, Rail, WorkspaceMessage};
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
    update(app, Message::Brush(BrushMessage::Radius(size)));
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
    update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Clay)));
    size(&mut app, 1.0);
    choose(&mut app, "Clay");
    assert_eq!(app.brush.radius, 4.5);

    update(&mut app, Message::Brush(BrushMessage::Strength(0.37)));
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
    update(&mut app, Message::Brush(BrushMessage::Strength(strength / 2.0)));
    size(&mut app, radius);
    update(&mut app, Message::Brush(BrushMessage::Strength(strength)));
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
    // A brush that leaves its size to the hand, and one saved with it.
    for (quarters, name) in (4..32).flat_map(|at| [(at, "Layer"), (at, "Draw")]) {
        let from = quarters as f32 / 4.0;
        choose(&mut app, name);
        size(&mut app, from);
        if name == "Draw" {
            save(&mut app);
        }
        choose(&mut app, name);
        update(&mut app, Message::Brush(BrushMessage::RadiusScaled(1.1)));
        assert_eq!(save_over(&app).as_deref(), Some(name), "{from} mm, up");
        update(&mut app, Message::Brush(BrushMessage::RadiusScaled(1.0 / 1.1)));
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
            update(app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
            size(app, 1.5);
            update(app, Message::Brush(BrushMessage::Strength(0.11)));
            update(app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
        }),
        ("Move", |app| {
            update(app, Message::RailChosen(Rail::Move));
            size(app, 9.0);
            update(app, Message::RailChosen(Rail::Brush));
        }),
        ("the mask", |app| {
            update(app, Message::RailChosen(Rail::Mask));
            size(app, 9.0);
            update(app, Message::Brush(BrushMessage::Strength(0.2)));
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
            app.page = None;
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
/// model scaled scales it, and a file opened sets it. For a brush that
/// says no size, one saved with its own, and one that came with its own,
/// whose size another change saved then leaves as it was kept.
#[test]
fn a_size_the_application_set_is_not_a_change() {
    for (name, saved) in [("Clay", None), ("Clay", Some(4.5)), ("Fine crease", None)] {
        let mut app = app_of_its_own();
        choose(&mut app, name);
        if let Some(saved) = saved {
            size(&mut app, saved);
            save(&mut app);
        }
        let kept = says(&app, name);
        let before = app.brush.radius;
        app.set_working_size(120.0);
        assert_ne!(app.brush.radius, before, "the size did not scale with the model");
        assert_eq!(save_over(&app), None, "{name} {saved:?}, scaled");
        assert_eq!(app.lit(), Some(at(&app, name)));
        studio(&mut app, StudioMessage::LazyChanged(8.0));
        save(&mut app);
        assert_eq!(says(&app, name), kept, "{name} {saved:?}, scaled and saved");
        size(&mut app, 3.7);
        app.set_working_size(60.0);
        assert_eq!(save_over(&app).as_deref(), Some(name), "changed, and then scaled");

        let path = app.places.data_file("opened.hani").expect("a data directory");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        size(&mut app, 5.0);
        app.save_project(&path);
        // The document is another file's from here, so that the first is
        // another sculpt and not the one that is open.
        app.save_project(&path.with_file_name("another.hani"));
        choose(&mut app, name);
        size(&mut app, 2.0);
        choose(&mut app, name);
        update(&mut app, Message::Document(DocumentMessage::OpenRecent(path)));
        assert!(app.status.starts_with("opened"), "{}", app.status);
        assert_eq!((app.brush.radius, save_over(&app)), (5.0, None), "a file opened");
    }
}

/// A size put back to the one from before a Save is changed from what was
/// saved; and one saved is not changed by the Restore of the first,
/// wherever the brush is when it is restored.
#[test]
fn a_brush_saved_is_as_if_taken_up_then() {
    let mut app = app_of_its_own();
    app.page = None;
    choose(&mut app, "Clay");
    let first = app.brush.radius;
    size(&mut app, 4.5);
    save(&mut app);
    size(&mut app, first);
    assert_eq!(save_over(&app).as_deref(), Some("Clay"));
    size(&mut app, 4.5);
    let clay = at(&app, "Clay");
    for (away, new) in [(Rail::Brush, 6.0), (Rail::Move, 7.0), (Rail::Paint, 8.0)] {
        update(&mut app, Message::RailChosen(away));
        studio(&mut app, StudioMessage::PresetRemoved(clay));
        update(&mut app, Message::RailChosen(Rail::Brush));
        assert_eq!((says(&app, "Clay"), save_over(&app)), ((None, None), None), "{away:?}");
        size(&mut app, new);
        save(&mut app);
        assert_eq!(says(&app, "Clay").0, Some(new));
    }
}

/// A size over what a fine lattice allows is held down when its tool comes
/// back to hand, and a coarser lattice after it makes no change of that.
#[test]
fn a_size_held_down_by_a_fine_lattice_is_no_change_on_a_coarser() {
    let mut app = app_of_its_own();
    app.page = None;
    choose(&mut app, "Clay");
    size(&mut app, 20.0);
    assert_eq!(app.brush.radius, 20.0);
    choose(&mut app, "Clay");
    resampled_to(&mut app, 0.15);
    update(&mut app, Message::RailChosen(Rail::Mask));
    update(&mut app, Message::RailChosen(Rail::Brush));
    assert!(app.brush.radius < 20.0, "nothing held it down");
    resampled_to(&mut app, 0.25);
    assert_eq!(save_over(&app), None);
}

/// A brush kept at more than a finer lattice allows, set by hand to the
/// most it does: that is what its tile gives, and no change.
#[test]
fn a_size_set_to_the_most_a_lattice_allows_stands_for_a_bigger_one_kept() {
    let mut app = app_of_its_own();
    choose(&mut app, "Clay");
    size(&mut app, 20.0);
    save(&mut app);
    resampled_to(&mut app, 0.15);
    let most = app.max_radius();
    assert!(most < 20.0, "nothing holds it down");
    size(&mut app, most);
    assert_eq!(save_over(&app), None);
    choose(&mut app, "Clay");
    assert_eq!((app.brush.radius, says(&app, "Clay").0), (most, Some(20.0)));
}

/// A sculpt opened gives the tool in hand the size it was saved at, and not
/// the strength, whichever tool either is: Draw had the mask's, and the mask
/// Draw's (issue 517). And the tools not in hand have their own back, or
/// start afresh, with nothing of the tool it was saved with.
#[test]
fn a_file_opened_leaves_the_strength_of_every_tool_alone() {
    const TOOLS: [Rail; 4] = [Rail::Brush, Rail::Move, Rail::Mask, Rail::Paint];
    let mut app = app_of_its_own();
    app.page = None;
    let path = |app: &Hani, at: usize| {
        app.places.data_file(&format!("strength-{at}.hani")).expect("a data directory")
    };
    std::fs::create_dir_all(path(&app, 0).parent().unwrap()).unwrap();
    for (at, saved_with) in TOOLS.into_iter().enumerate() {
        update(&mut app, Message::RailChosen(saved_with));
        update(&mut app, Message::Brush(BrushMessage::Radius(2.25)));
        update(&mut app, Message::Brush(BrushMessage::Strength(0.77)));
        app.save_project(&path(&app, at));
        assert!(app.status.starts_with("saved"), "{}", app.status);
    }
    for (at, saved_with) in TOOLS.into_iter().enumerate() {
        for in_hand in TOOLS {
            let case = format!("saved with {saved_with:?}, opened with {in_hand:?}");
            let mut app = app_over(app.places.clone());
            app.page = None;
            update(&mut app, Message::RailChosen(in_hand));
            update(&mut app, Message::Brush(BrushMessage::Strength(0.31)));
            let saved = path(&app, at);
            update(&mut app, Message::Document(DocumentMessage::OpenRecent(saved)));
            assert!(app.status.starts_with("opened"), "{case}: {}", app.status);
            assert_eq!((app.brush.radius, app.brush.strength), (2.25, 0.31), "{case}");
            for other in TOOLS.into_iter().filter(|other| *other != in_hand) {
                update(&mut app, Message::RailChosen(other));
                assert_ne!(app.brush.strength, 0.77, "{case}: then {other:?}");
                assert_ne!(app.brush.strength, 0.31, "{case}: then {other:?}");
            }
        }
    }
}

/// A brush of one's own forgotten, in hand or put by, and another taken in
/// under its name: that one is not what is in hand, and Save does not go
/// over it.
#[test]
fn a_brush_given_a_forgotten_ones_name_is_not_taken_for_it() {
    for away in [Rail::Brush, Rail::Move, Rail::Paint] {
        for by_hand in [false, true] {
            let mut app = app_of_its_own();
            app.page = None;
            choose(&mut app, "Clay");
            studio(&mut app, StudioMessage::LazyChanged(8.0));
            save_as(&mut app, "Gouge");
            let gouge = at(&app, "Gouge");
            update(&mut app, Message::RailChosen(away));
            if by_hand {
                Presets::erase(&app.places, "Gouge").expect("the file is taken away");
                studio(&mut app, StudioMessage::BrushesReloaded);
            } else {
                studio(&mut app, StudioMessage::PresetRemoved(gouge));
            }
            let file =
                ("g.brush".to_string(), "format = 1\nGouge = brush:Draw, size:2\n".to_string());
            studio(&mut app, StudioMessage::BrushImported(Some(vec![Ok(file)])));
            assert_eq!(app.status, "imported 1: Gouge");
            let came = app.studio.presets.clone();
            update(&mut app, Message::RailChosen(Rail::Brush));
            assert_eq!(app.studio.lazy_px, 8.0, "the brush in hand went with its name");
            assert_eq!(save_over(&app).as_deref(), Some("Clay"), "{away:?}");
            save(&mut app);
            assert!(app.studio.presets.list.contains(&came.list[0]), "{away:?}");
        }
    }
}

/// Draw, which the application starts with, saved at a size and with a
/// lead: started again, it is in hand as it was saved, and says nothing.
#[test]
fn the_application_starts_with_its_brush_as_it_was_saved() {
    let mut app = app_of_its_own();
    size(&mut app, 9.0);
    studio(&mut app, StudioMessage::LazyChanged(8.0));
    save(&mut app);
    let mut app = app_over(app.places.clone());
    assert_ne!(app.brush.radius, 9.0);
    let status = app.status.clone();
    app.palette_at_start();
    assert_eq!((app.brush.radius, app.studio.lazy_px), (9.0, 8.0));
    assert_eq!((save_over(&app), app.lit()), (None, Some(at(&app, "Draw"))));
    assert_eq!(app.status, status, "it was said to be chosen");
    // Its family's own button takes it up at the size its tool was left at,
    // which is not the size it was saved with.
    size(&mut app, 4.0);
    update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
    studio(&mut app, StudioMessage::LazyChanged(8.0));
    assert_eq!((app.brush.radius, save_over(&app).as_deref()), (4.0, Some("Draw")));
}

/// A brush file that is not read is said at the start and when the brushes
/// are read again, beside what else there is to say: a crash is said once,
/// and the notice stood in its place.
#[test]
fn an_unread_brush_file_is_said_beside_the_rest() {
    let mut app = app_of_its_own();
    save_as(&mut app, "Mine");
    let kept = app.places.data_file("brushes").expect("a data directory");
    std::fs::write(kept.join("old.brush"), "Old = brush:Clay\n").expect("writing");
    let unread = "brushes not read: old.brush does not begin with format = 1";
    let mut app = app_over(app.places.clone());
    app.status = Status::refused("the last session crashed");
    app.palette_at_start();
    assert_eq!(app.status, format!("the last session crashed; {unread}"));
    app.status = Status::default();
    app.palette_at_start();
    assert_eq!(app.status, unread);
    studio(&mut app, StudioMessage::BrushesReloaded);
    assert_eq!(app.status, format!("brushes read again: 1 of your own; {unread}"));
    assert!(app.status.is_a_refusal(), "a file not read is a refusal");
}

/// A brush whose file says another size since, read again, and one whose
/// first size is restored: what is in hand is not that, says so, and
/// Revert takes it up. In hand or put by, and a file opened after it.
#[test]
fn a_size_said_since_is_not_the_one_in_hand() {
    for restored in [false, true] {
        for away in [Rail::Brush, Rail::Move, Rail::Paint] {
            let mut app = app_of_its_own();
            app.page = None;
            let (name, now) = if restored { ("Fine crease", 1.5) } else { ("Gouge", 2.5) };
            choose(&mut app, "Fine crease");
            size(&mut app, 3.0);
            if restored {
                save(&mut app);
            } else {
                save_as(&mut app, name);
            }
            assert_eq!(save_over(&app), None);
            update(&mut app, Message::RailChosen(away));
            if restored {
                let at = at(&app, name);
                studio(&mut app, StudioMessage::PresetRemoved(at));
            } else {
                let mut other = app.studio.presets.list[0].clone();
                other.size_mm = Some(now);
                Presets::write(&app.places, &other).expect("the file is written");
                studio(&mut app, StudioMessage::BrushesReloaded);
            }
            update(&mut app, Message::RailChosen(Rail::Brush));
            assert_eq!(says(&app, name).0, Some(now));
            let told = (app.brush.radius, save_over(&app));
            assert_eq!(told, (3.0, Some(name.to_string())), "{away:?}");
            app.size_set_by_a_file();
            assert_eq!(save_over(&app).as_deref(), Some(name), "a file opened");
            update(&mut app, Message::Keep(KeepMessage::Revert));
            assert_eq!((app.brush.radius, save_over(&app)), (now, None), "{away:?}");
        }
    }
}

/// The same of a strength.
#[test]
fn a_strength_said_since_is_not_the_one_in_hand() {
    let mut app = app_of_its_own();
    let file = |strength: f32| {
        let text = format!("Gouge = brush:Clay, strength:{strength}\n");
        super::super::presets::lines_of(&text).next().expect("a brush")
    };
    Presets::write(&app.places, &file(0.5)).expect("the file is written");
    studio(&mut app, StudioMessage::BrushesReloaded);
    choose(&mut app, "Gouge");
    assert_eq!((app.brush.strength, save_over(&app)), (0.5, None));
    Presets::write(&app.places, &file(0.75)).expect("the file is written");
    studio(&mut app, StudioMessage::BrushesReloaded);
    assert_eq!((app.brush.strength, save_over(&app).as_deref()), (0.5, Some("Gouge")));
    // Put by over another document it is as it was.
    update(&mut app, Message::RailChosen(Rail::Mask));
    app.reset_sculpt_to(8.0);
    update(&mut app, Message::RailChosen(Rail::Brush));
    assert_eq!((app.brush.strength, save_over(&app).as_deref()), (0.5, Some("Gouge")));
    update(&mut app, Message::Keep(KeepMessage::Revert));
    assert_eq!((app.brush.strength, save_over(&app)), (0.75, None));
}

/// A part over a changed Clay, kept as a brush, saved again and put away:
/// Clay is changed still, and is what Save goes over. And the same where
/// the brush under the part is one forgotten meanwhile, whose name another
/// has been given.
#[test]
fn a_part_kept_over_a_changed_brush_leaves_it_changed() {
    let ball = || Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball))));
    let mut app = app_of_its_own();
    app.page = None;
    choose(&mut app, "Clay");
    size(&mut app, 7.0);
    update(&mut app, ball());
    save_as(&mut app, "My ball");
    assert_eq!(save_over(&app), None);
    app.set_working_size(120.0);
    assert_eq!(save_over(&app), None, "the part scaled with the model");
    size(&mut app, 6.0);
    assert_eq!(save_over(&app).as_deref(), Some("My ball"));
    save(&mut app);
    assert_eq!((says(&app, "My ball").0, save_over(&app)), (Some(6.0), None));
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert_eq!(save_over(&app).as_deref(), Some("Clay"));
    // And with another workspace, or Move, between.
    for (away, back) in [
        (
            Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)),
            Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)),
        ),
        (Message::RailChosen(Rail::Move), Message::RailChosen(Rail::Brush)),
    ] {
        update(&mut app, ball());
        save_as(&mut app, if matches!(away, Message::RailChosen(_)) { "Two" } else { "One" });
        let part = app.kept_as.from.clone();
        let changed = app.brush.radius - 1.0;
        size(&mut app, changed);
        update(&mut app, away);
        update(&mut app, back);
        assert!(app.inserting());
        assert_eq!(save_over(&app), part);
        update(&mut app, Message::Add(AddMessage::Chosen(None)));
        assert_eq!(save_over(&app).as_deref(), Some("Clay"));
    }

    studio(&mut app, StudioMessage::LazyChanged(8.0));
    save_as(&mut app, "Gouge");
    update(&mut app, ball());
    save_as(&mut app, "My other ball");
    let gouge = at(&app, "Gouge");
    studio(&mut app, StudioMessage::PresetRemoved(gouge));
    let file = ("g.brush".to_string(), "format = 1\nGouge = brush:Clay, size:2\n".to_string());
    studio(&mut app, StudioMessage::BrushImported(Some(vec![Ok(file)])));
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert_eq!(save_over(&app).as_deref(), Some("Clay"), "the new Gouge is not in hand");
}

/// A part kept over a changed Clay, changed and put back by Revert: Clay is
/// under it still, and changed.
#[test]
fn revert_of_a_part_leaves_the_brush_under_it() {
    let mut app = app_of_its_own();
    app.page = None;
    choose(&mut app, "Clay");
    size(&mut app, 7.0);
    update(&mut app, Message::Brush(BrushMessage::Strength(0.6)));
    studio(&mut app, StudioMessage::LazyChanged(9.0));
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
    save_as(&mut app, "My ball");
    size(&mut app, 2.0);
    update(&mut app, Message::Keep(KeepMessage::Revert));
    assert!(app.inserting());
    assert_eq!((app.brush.radius, save_over(&app)), (7.0, None));
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert_eq!((app.brush.kind, app.studio.lazy_px), (BrushKind::Clay, 9.0));
    assert_eq!(save_over(&app).as_deref(), Some("Clay"));
    save(&mut app);
    assert_eq!(says(&app, "Clay"), (Some(7.0), Some(0.6)), "as set before the part");
}

/// A part kept over Move, which was taken up from a changed Clay: the
/// rail's Brush gives back the part as it was kept, and Clay under it as
/// Clay, changed. Neither is taken for the other, or for Move.
#[test]
fn a_part_kept_over_move_comes_back_over_the_brush_before_it() {
    let mut app = app_of_its_own();
    app.page = None;
    choose(&mut app, "Clay");
    studio(&mut app, StudioMessage::LazyChanged(9.0));
    update(&mut app, Message::RailChosen(Rail::Move));
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
    save_as(&mut app, "My ball");
    update(&mut app, Message::RailChosen(Rail::Paint));
    update(&mut app, Message::RailChosen(Rail::Brush));
    assert!(app.inserting());
    let taken = |app: &Hani| app.taken_up().map(|taken| taken.preset.name);
    assert_eq!(taken(&app).as_deref(), Some("My ball"));
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert_eq!((app.brush.kind, app.studio.lazy_px), (BrushKind::Clay, 9.0));
    assert_eq!(save_over(&app).as_deref(), Some("Clay"));
}

/// Move and Paint start stronger than a brush laid down stamp by stamp may
/// be. Kept so, they come back so, and the slider goes as far.
#[test]
fn a_brush_kept_at_its_whole_strength_comes_back_at_it() {
    for rail in [Rail::Move, Rail::Paint] {
        let mut app = app_of_its_own();
        app.page = None;
        update(&mut app, Message::RailChosen(rail));
        assert_eq!((app.brush.strength, app.strength_spec().most()), (1.0, 1.0), "{rail:?}");
        save_as(&mut app, "Tug");
        let mut app = app_over(app.places.clone());
        app.page = None;
        app.palette_at_start();
        choose(&mut app, "Tug");
        assert_eq!((app.brush.strength, save_over(&app)), (1.0, None), "{rail:?}");
        assert_eq!(says(&app, "Tug").1, Some(1.0), "{rail:?}");
    }
}

/// A part kept in Transform is in hand as that brush when Transform is come
/// back to, where the rail takes the part up before the brush under it;
/// and one forgotten while it was away is not the next of its name.
#[test]
fn a_part_left_in_a_workspace_is_the_brush_it_was_kept_as() {
    let ball = Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball))));
    for (home, forgotten) in [
        (Workspace::Transform, false),
        (Workspace::Transform, true),
        (Workspace::Sculpt, false),
        (Workspace::Sculpt, true),
    ] {
        let mut app = app_of_its_own();
        app.page = None;
        choose(&mut app, "Clay");
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(home)));
        update(&mut app, ball.clone());
        save_as(&mut app, "My ball");
        let changed = app.brush.radius + 1.0;
        size(&mut app, changed);
        assert_eq!(save_over(&app).as_deref(), Some("My ball"));
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
        if forgotten {
            let at = at(&app, "My ball");
            studio(&mut app, StudioMessage::PresetRemoved(at));
            let file =
                ("b.brush".to_string(), "format = 1\nMy ball = add:ball, size:2\n".to_string());
            studio(&mut app, StudioMessage::BrushImported(Some(vec![Ok(file)])));
            assert_eq!(app.status, "imported 1: My ball");
        }
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(home)));
        assert!(app.inserting(), "{home:?}");
        let over = (!forgotten).then(|| "My ball".to_string());
        assert_eq!(save_over(&app), over, "{home:?}, forgotten {forgotten}");
    }
}

/// A paint brush of one's own, changed, with the mask over it and the
/// rail's Paint pressed: it is that brush still, and changed.
#[test]
fn a_changed_paint_brush_is_still_that_brush_after_the_mask() {
    let mut app = app_of_its_own();
    app.page = None;
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
    save_as(&mut app, "My paint");
    size(&mut app, 5.0);
    assert_eq!(save_over(&app).as_deref(), Some("My paint"));
    update(&mut app, Message::RailChosen(Rail::Mask));
    update(&mut app, Message::RailChosen(Rail::Paint));
    assert_eq!((app.brush.radius, save_over(&app).as_deref()), (5.0, Some("My paint")));
}

/// A change of what a brush does brings out the numbers of another tool:
/// Save keeps those, which are in hand, and not the ones it had.
#[test]
fn save_keeps_the_numbers_a_change_of_effect_brings_out() {
    let mut app = app_of_its_own();
    choose(&mut app, "Fine crease");
    let had = says(&app, "Fine crease");
    studio(&mut app, StudioMessage::ActionsChosen(Actions::PINCH));
    let now = (Some(app.brush.radius), Some(app.brush.strength));
    assert_ne!(had, now);
    save(&mut app);
    assert_eq!((says(&app, "Fine crease"), save_over(&app)), (now, None));

    choose(&mut app, "Rivet row");
    let had = says(&app, "Rivet row").0;
    studio(&mut app, StudioMessage::StampAlongChanged(0.0));
    let now = Some(app.brush.radius);
    assert_ne!(had, now);
    save(&mut app);
    assert_eq!((says(&app, "Rivet row").0, save_over(&app)), (now, None));
}

/// Something else saved in a brush whose size a file opened has moved
/// since: it stays as it was kept, and the brush is not changed from what was
/// just saved.
#[test]
fn a_brush_saved_after_the_application_moved_it_is_unchanged() {
    let mut app = app_of_its_own();
    choose(&mut app, "Fine crease");
    let kept = says(&app, "Fine crease");
    app.brush.radius = 2.5;
    app.size_set_by_a_file();
    assert_eq!(save_over(&app), None);
    studio(&mut app, StudioMessage::LazyChanged(8.0));
    save(&mut app);
    assert_eq!((says(&app, "Fine crease"), save_over(&app)), (kept, None));
}

/// A row of stamps has its own size whichever tool is up over it: taken
/// into Transform, or taken up there, it is unchanged.
#[test]
fn a_row_of_stamps_is_unchanged_under_transforms_tools() {
    let mut app = app_of_its_own();
    app.page = None;
    choose(&mut app, "Rivet row");
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    assert_ne!(app.tool, super::super::Tool::Sculpt);
    let row = says(&app, "Rivet row").0;
    let in_hand = |app: &Hani| app.preset_now(String::new()).size_mm;
    assert_eq!((in_hand(&app), save_over(&app)), (row, None), "taken there");
    choose(&mut app, "Clay");
    choose(&mut app, "Rivet row");
    assert_eq!((in_hand(&app), save_over(&app)), (row, None), "taken up there");
}

/// A brush bigger than the document allows comes up at what it allows,
/// which is no change, and another change saved leaves its size be.
#[test]
fn a_size_held_down_by_the_document_is_not_written_over() {
    let mut app = app_of_its_own();
    let file = ("big.brush".to_string(), "format = 1\nBig = brush:Clay, size:90\n".to_string());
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
        update(&mut app, Message::Brush(BrushMessage::Strength(strength / 2.0)));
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

    let file =
        ("mine.brush".to_string(), "format = 1\nMine = add:Models, model:Ball\n".to_string());
    studio(&mut app, StudioMessage::BrushImported(Some(vec![Ok(file)])));
    choose(&mut app, "Mine");
    assert_eq!(app.live_brush_name(), "MINE");
    let a_box = Insert::Shape(Form::Box);
    update(&mut app, Message::Add(AddMessage::Chosen(Some(a_box))));
    assert_eq!(save_over(&app).as_deref(), Some("Mine"));
}
