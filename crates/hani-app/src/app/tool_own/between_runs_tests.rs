// SPDX-License-Identifier: AGPL-3.0-only

//! The tools' own numbers from one run to the next (issue 588), by the
//! messages a person's clicks and drags send, the application closed and
//! started over the same folders. What another document does to a kept brush
//! put by is in `app/names_that_outlive_tests.rs`.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use hani_core::brush::compound::{Profile, Shape};
use hani_core::testing::Scratch;
use hani_core::{BrushKind, FalloffCurve};
use proptest::prelude::*;
use proptest::test_runner::TestCaseResult;

use super::super::tool_own_tests::back_to_draw;
use super::super::{Hani, Own, Owner};
use super::{Comes, SizesFor};
use crate::app::KeepMessage;
use crate::app::context::{RADIUS_KEY, STRENGTH_KEY};
use crate::app::net::Net;
use crate::app::restart::Install;
use crate::app::takes::takes_tests::{Row, every_row, set_up_in};
use crate::app::takes::{Edge, State, Surfaces, Weighs};
use crate::app::test_support::{
    app_of_its_own, app_over, centre_of_viewport, drag_holding, imported_with, key_down, press,
    release, update, with_an_update,
};
use crate::app::workbench::Piece;
use crate::app::{
    BrushMessage, ConfirmChoice, DockTab, DocumentMessage, FieldMessage, ImportPayload,
    MIN_STRENGTH, PaintTouch, PaintTouchMessage, Rail, SaveMessage, StudioMessage, TitleBarMessage,
    UpdateMessage, WorkbenchMessage, Workspace, WorkspaceMessage,
};
use crate::message::Message;
use crate::paths::Places;
use crate::ui::Release;

/// The application started over the folders of the last run, as `Hani::new`
/// starts it.
fn started(places: Places) -> Hani {
    let mut app = app_over(places);
    app.page = None;
    app.tools_at_start(|_| None);
    app
}

/// The window closed, and the application started again.
fn again(mut app: Hani) -> Hani {
    app.unsaved = false;
    update(
        &mut app,
        Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())),
    );
    let places = app.places.clone();
    drop(app);
    started(places)
}

fn brush(app: &mut Hani, kind: BrushKind) {
    update(app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    update(app, Message::RailChosen(Rail::Brush));
    update(app, Message::Brush(BrushMessage::Kind(kind)));
}

fn file(app: &Hani) -> PathBuf {
    app.places.config_file("tools.conf").expect("a test's places have a settings folder")
}

/// What is in it, or nothing where it is not there.
fn written(app: &Hani) -> String {
    std::fs::read_to_string(file(app)).unwrap_or_default()
}

/// The brush in hand kept under a name of its own.
fn keep_as(app: &mut Hani, name: &str) {
    for message in [
        KeepMessage::SaveAsOpened,
        KeepMessage::SaveAsNamed(name.to_string()),
        KeepMessage::SaveAsKept,
    ] {
        update(app, Message::Keep(message));
    }
}

/// The kept brush of that name taken up from the palette.
fn take(app: &mut Hani, name: &str) {
    let palette = app.studio.presets.palette();
    let at = palette.iter().position(|(brush, _)| brush.name == name).expect("the brush");
    update(app, Message::Studio(StudioMessage::PresetChosen(at)));
}

/// The application killed, with nothing written since the last message, and
/// started again.
fn killed(app: Hani) -> Hani {
    started(app.places.clone())
}

/// The cross-section and the strength `owner` has, as its stamp has them.
fn shares(app: &Hani, owner: Owner) -> (Profile, f32) {
    let own = app.own(owner);
    (owner.profile(own), own.strength)
}

/// Each tool is as it was in `before`.
fn as_they_were(before: &[(Owner, Own)], app: &Hani) -> TestCaseResult {
    for (owner, was) in before {
        prop_assert!(Owner::every().any(|named| named == *owner), "{owner:?} has no name");
        prop_assert_eq!(app.own(*owner).radius, was.radius, "{:?}", owner);
        // What a control of it sets, which is what is kept.
        let (now, was) = (shares(app, *owner), (owner.profile(*was), was.strength));
        if owner.has_a_falloff() {
            prop_assert_eq!(now.0.shape, was.0.shape, "{:?}", owner);
        }
        if owner.has_a_flat_middle() {
            prop_assert_eq!(now.0.plateau, was.0.plateau, "{:?}", owner);
        }
        if owner.has_a_strength() {
            prop_assert_eq!(now.1, was.1, "{:?}", owner);
        }
    }
    Ok(())
}

/// A tool of the table of `app/takes_tests.rs` taken up and given numbers.
fn set(app: Hani, row: Row, numbers: (f32, f32, usize, f32)) -> Hani {
    let (radius, share, shape, plateau) = numbers;
    let mut app = app;
    back_to_draw(&mut app);
    let mut app = set_up_in(app, row);
    // By way of another size: a number set to what it is already is no change,
    // and a tool with none is only taken up.
    update(&mut app, Message::Brush(BrushMessage::Radius(if radius > 5.0 { 1.0 } else { 9.0 })));
    update(&mut app, Message::Brush(BrushMessage::Radius(radius)));
    // A share of the way its slider goes, which is all a control can send.
    let spec = app.strength_spec();
    let strength = spec.least() + share * (spec.most() - spec.least());
    update(&mut app, Message::Brush(BrushMessage::Strength(strength)));
    update(
        &mut app,
        match FalloffCurve::ALL.get(shape) {
            Some(curve) => Message::Brush(BrushMessage::Falloff(*curve)),
            None => Message::Studio(StudioMessage::RoundChosen),
        },
    );
    update(&mut app, Message::Studio(StudioMessage::PlateauChanged(plateau)));
    app
}

/// The tools whose numbers the ones in hand are.
fn in_hand(app: &Hani) -> [Owner; 2] {
    [app.owners().radius, app.owners().falloff]
}

/// The numbers of the tools `set`. One only passed on the way to another, as
/// the paint brush is on the way to Wash, was given none.
fn numbers_of(app: &Hani, set: &[Owner]) -> Vec<(Owner, Own)> {
    app.every_own().into_iter().filter(|(owner, _)| set.contains(owner)).collect()
}

/// Every tool there is set to numbers of its own, and found with them in the
/// next run: the two paint benches' apart, the one in hand at the close among
/// them.
#[test]
fn every_tool_comes_back_as_it_was_left() {
    let mut app = started(Places::of_its_own("588-every"));
    for (at, row) in every_row().into_iter().enumerate() {
        let at = at as f32;
        app = set(app, row, (0.5 + 0.1 * at, 0.05 + 0.01 * at, at as usize % 5, 0.01 * at));
    }
    // And the paint brush in Sculpt, which is not the one in Paint.
    back_to_draw(&mut app);
    update(&mut app, Message::RailChosen(Rail::Paint));
    update(&mut app, Message::Brush(BrushMessage::Radius(9.0)));
    update(&mut app, Message::Brush(BrushMessage::Strength(0.77)));
    let before = app.every_own();
    let of_brushes = |bench| Owner::Paint(bench, PaintTouch::Loaded);
    let [here, there] =
        [super::super::Bench::Shaping, super::super::Bench::Painting].map(of_brushes);
    assert_eq!((app.own(here).radius, app.own(here).strength), (9.0, 0.77));
    assert_ne!(app.own(there).radius, 9.0);
    let app = again(app);
    as_they_were(&before, &app).unwrap_or_else(|why| panic!("{why}"));
    assert!(before.len() > 15, "the walk took up {} tools", before.len());
    // The tool in hand at a start is Draw, at what Draw was left at.
    assert_eq!(app.owners().radius, Owner::Brush(BrushKind::Draw));
    assert_eq!(app.brush.radius, app.own(Owner::Brush(BrushKind::Draw)).radius);
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// Any numbers on any tools, in any order: the application closed and
    /// started again has them, and closed and started once more has them
    /// still. Not of *Simple shapes*, a brush of the palette of its own, with
    /// which in hand nothing is kept for Draw.
    #[test]
    fn any_numbers_on_any_tools_are_there_in_the_next_run(
        sets in proptest::collection::vec(
            (any::<proptest::sample::Index>(), 0.0f32..40.0, 0.0f32..=1.0, 0usize..8, 0.0f32..=1.0),
            1..6,
        ),
    ) {
        let mut rows = every_row();
        rows.retain(|row| *row != Row::Insert);
        let mut app = started(Places::of_its_own("588-any"));
        let mut were_set = Vec::new();
        for (row, radius, strength, shape, plateau) in sets {
            app = set(app, *row.get(&rows), (radius, strength, shape, plateau));
            were_set.extend(in_hand(&app));
        }
        let before = numbers_of(&app, &were_set);
        let app = again(app);
        as_they_were(&before, &app)?;
        as_they_were(&before, &again(app))?;
    }
}

/// Two sculpts, each with a size of its own in its view.
struct Sculpts {
    folder: Scratch,
}

const OF_THE_VIEW: [f32; 2] = [4.5, 5.5];

impl Sculpts {
    fn new(name: &str) -> Self {
        let kept = Self { folder: Scratch::new(name) };
        for (path, size) in [kept.first(), kept.second()].into_iter().zip(OF_THE_VIEW) {
            let mut app = app_of_its_own();
            update(&mut app, Message::Brush(BrushMessage::Radius(size)));
            app.save_project(&path);
            assert!(path.exists(), "the fixture saved nothing: {}", app.status);
        }
        kept
    }

    fn first(&self) -> PathBuf {
        self.folder.join("first.hani")
    }

    fn second(&self) -> PathBuf {
        self.folder.join("second.hani")
    }
}

fn open(app: &mut Hani, path: &Path) {
    app.unsaved = false;
    let documents = app.documents;
    update(app, Message::Document(DocumentMessage::OpenChosen(Some(path.to_path_buf()))));
    assert_ne!(app.documents, documents, "not opened: {}", app.status);
}

const TOOLS: [BrushKind; 3] = [BrushKind::Clay, BrushKind::Smooth, BrushKind::Draw];

/// Three brushes each given numbers, `by` larger than those of 0.
fn work(app: &mut Hani, by: f32) {
    for (at, kind) in TOOLS.into_iter().enumerate() {
        brush(app, kind);
        update(app, Message::Brush(BrushMessage::Radius(1.0 + at as f32 + by)));
        update(app, Message::Brush(BrushMessage::Strength(0.2 + 0.1 * at as f32)));
        update(
            app,
            Message::Brush(BrushMessage::Falloff(
                [FalloffCurve::Sharp, FalloffCurve::Linear][at % 2],
            )),
        );
    }
}

/// The sizes of the three as each is taken up in turn, and that the shares
/// are what [`work`] gave them.
fn sizes(app: &mut Hani, case: &str) -> [f32; 3] {
    let mut at = 0.0;
    TOOLS.map(|kind| {
        brush(app, kind);
        let curve = [FalloffCurve::Sharp, FalloffCurve::Linear][at as usize % 2];
        assert_eq!((app.brush.falloff, app.brush.strength), (curve, 0.2 + 0.1 * at), "{case}");
        at += 1.0;
        app.brush.radius
    })
}

const LEFT: [f32; 3] = [1.0, 2.0, 3.0];

/// What a run does before the sizes are looked at.
type Does = fn(&mut Hani, &Sculpts);

fn import(app: &mut Hani) {
    app.unsaved = false;
    let mut read = imported_with(None);
    read.volume.seed_sphere(glam::Vec3::ZERO, 6.0);
    read.volume.mark_everything_dirty();
    read.report.longest_mm = 12.0;
    update(app, Message::Document(DocumentMessage::ImportLoaded(ImportPayload::new(Ok(read)))));
}

/// A crash net of the sculpt in `of` recovered. The net goes with it.
fn recover(app: &mut Hani, of: PathBuf) {
    app.unsaved = false;
    let net = of.with_file_name("net.hani");
    std::fs::copy(&of, &net).expect("a net to recover");
    app.net = Net::offering(net);
    update(app, Message::Document(DocumentMessage::RecoverAutosave));
}

/// The sizes set on a sculpt, and what is done in the next run: opened again
/// by any road, that sculpt has them, whatever was set on the starting ball
/// before it; any other, and a crash net, starts them afresh, at the one size
/// in hand. The falloff and the strength stay whatever comes.
#[test]
fn the_sizes_are_the_sculpts_they_were_set_on() {
    // What is done, and the size every tool then has, or the ones it was left
    // at.
    let cases: [(&str, Does, Option<f32>); 13] = [
        ("nothing", |_, _| {}, None),
        ("opened again", |app, kept| open(app, &kept.first()), None),
        (
            "opened again after an update",
            |app, kept| app.resume(kept.first(), web_time::Instant::now()),
            None,
        ),
        (
            "opened again with sizes set on the ball",
            |app, kept| {
                work(app, 7.0);
                open(app, &kept.first());
            },
            None,
        ),
        // A net does not say what it is one of, and has a size in its view.
        ("recovered", |app, kept| recover(app, kept.second()), Some(OF_THE_VIEW[1])),
        ("its own net", |app, kept| recover(app, kept.first()), Some(OF_THE_VIEW[0])),
        (
            "opened twice",
            |app, kept| {
                open(app, &kept.first());
                open(app, &kept.first());
            },
            None,
        ),
        (
            "opened from the workbench",
            |app, kept| {
                open(app, &kept.first());
                update(app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
                open(app, &kept.first());
            },
            None,
        ),
        ("another opened", |app, kept| open(app, &kept.second()), Some(OF_THE_VIEW[1])),
        (
            "another opened, and it again",
            |app, kept| {
                open(app, &kept.second());
                open(app, &kept.first());
            },
            Some(OF_THE_VIEW[0]),
        ),
        (
            "a new sculpt",
            |app, _| {
                app.unsaved = false;
                update(app, Message::Document(DocumentMessage::NewSculpt));
            },
            Some(LEFT[2]),
        ),
        ("a mesh", |app, _| import(app), Some(12.0 / 20.0)),
        (
            "another recovered later",
            |app, kept| {
                open(app, &kept.first());
                recover(app, kept.second());
            },
            Some(OF_THE_VIEW[1]),
        ),
    ];
    let kept = Sculpts::new("588-sculpts");
    for (case, does, all) in cases {
        let mut app = started(Places::of_its_own("588-sizes"));
        open(&mut app, &kept.first());
        work(&mut app, 0.0);
        let mut app = again(app);
        does(&mut app, &kept);
        // Of a size gone, what is shown is the one in hand.
        let now = sizes(&mut app, case);
        assert_eq!(now, all.map_or(LEFT, |size| [size; 3]), "{case}");
        // And one more run finds them so.
        let mut app = again(app);
        assert_eq!(sizes(&mut app, case), now, "{case}, a run later");
    }
}

/// A sculpt never saved: its sizes are there at the next start, on the ball,
/// and on no file and no crash net; and saved under a name, they are that
/// file's.
#[test]
fn the_sizes_of_a_sculpt_never_saved_are_no_files() {
    let kept = Sculpts::new("588-unsaved");
    let worked = || {
        let mut app = started(Places::of_its_own("588-ball"));
        work(&mut app, 0.0);
        app
    };
    let cases: [(&str, Does, [f32; 3]); 3] = [
        ("nothing", |_, _| {}, LEFT),
        ("recovered", |app, kept| recover(app, kept.first()), [OF_THE_VIEW[0]; 3]),
        ("a file", |app, kept| open(app, &kept.first()), [OF_THE_VIEW[0]; 3]),
    ];
    for (case, does, expected) in cases {
        let mut app = again(worked());
        does(&mut app, &kept);
        assert_eq!(sizes(&mut app, case), expected, "{case}");
    }
    let mut app = worked();
    let saved = kept.folder.join("saved as.hani");
    app.save_project(&saved);
    let mut app = again(app);
    open(&mut app, &saved);
    assert_eq!(sizes(&mut app, "saved"), LEFT);
}

/// Started and closed with nothing set, or with a strength alone, the sizes
/// go on being the sculpt's they were set on; and with a size set on the
/// starting ball they are the ball's.
#[test]
fn a_run_that_sets_no_size_leaves_the_sculpt_its_sizes() {
    let kept = Sculpts::new("588-between");
    let runs: [(&str, Does, [f32; 3]); 3] = [
        ("nothing", |_, _| {}, LEFT),
        (
            "another tool taken up and its strength set",
            |app, _| {
                brush(app, BrushKind::Inflate);
                update(app, Message::Brush(BrushMessage::Strength(0.33)));
            },
            LEFT,
        ),
        (
            "a size",
            |app, _| {
                brush(app, BrushKind::Clay);
                update(app, Message::Brush(BrushMessage::Radius(8.0)));
            },
            [OF_THE_VIEW[0]; 3],
        ),
    ];
    for (case, does, expected) in runs {
        let mut app = started(Places::of_its_own("588-run"));
        open(&mut app, &kept.first());
        work(&mut app, 0.0);
        let mut app = again(app);
        does(&mut app, &kept);
        let mut app = again(app);
        // Taken up on the ball, it was given no size on that sculpt.
        assert!(!written(&app).contains("brush.inflate:"), "{case}: {}", written(&app));
        open(&mut app, &kept.first());
        assert_eq!(sizes(&mut app, case), expected, "{case}");
    }
}

/// A tool picked and worked with, and no number of it moved, is what it was
/// left at in the next run: at the size and the falloff that were in hand as
/// it was picked, and not at the ones in hand then.
#[test]
fn a_tool_only_worked_with_is_as_it_was_left_in_the_next_run() {
    let kept = Sculpts::new("588-worked-with");
    let smooth = Owner::Brush(BrushKind::Smooth);
    type Pick = fn(&mut Hani);
    let picked: [(&str, Pick, Owner); 4] = [
        ("Smooth", |app| brush(app, BrushKind::Smooth), smooth),
        ("the mask", |app| update(app, Message::RailChosen(Rail::Mask)), Owner::Mask),
        (
            "the paint brush",
            |app| update(app, Message::RailChosen(Rail::Paint)),
            Owner::Paint(super::super::Bench::Shaping, PaintTouch::Loaded),
        ),
        ("Inflate", |app| brush(app, BrushKind::Inflate), Owner::Brush(BrushKind::Inflate)),
    ];
    for (case, pick, owner) in picked {
        for in_hand_at_the_close in [true, false] {
            let mut app = started(Places::of_its_own("588-worked-with-own"));
            open(&mut app, &kept.first());
            brush(&mut app, BrushKind::Clay);
            update(&mut app, Message::Brush(BrushMessage::Radius(8.0)));
            update(&mut app, Message::Brush(BrushMessage::Strength(0.6)));
            update(&mut app, Message::Brush(BrushMessage::Falloff(FalloffCurve::Sharp)));
            pick(&mut app);
            press(&mut app, centre_of_viewport());
            release(&mut app);
            if !in_hand_at_the_close {
                brush(&mut app, BrushKind::Clay);
            }
            let left = (8.0, shares(&app, owner));
            assert_eq!(left.1.0.shape, Shape::Sharp, "{case}");
            let mut app = again(app);
            open(&mut app, &kept.first());
            let now = (app.own(owner).radius, shares(&app, owner));
            assert_eq!(now, left, "{case}, in hand: {in_hand_at_the_close}");
        }
    }
}

/// A tool taken up while a size of another could not be written has its place
/// in the row as that one is, once it can be.
#[test]
fn a_tool_taken_up_while_the_sizes_are_owed_has_its_place_among_them() {
    let mut app = started(Places::of_its_own("588-owed"));
    // A folder in the file's place is neither read nor written over.
    let in_its_place = file(&app);
    std::fs::create_dir_all(&in_its_place).expect("a folder");
    brush(&mut app, BrushKind::Clay);
    update(&mut app, Message::Brush(BrushMessage::Radius(2.0)));
    assert!(app.settings.is_owed(&crate::settings::TOOL_SIZES), "it was written");
    brush(&mut app, BrushKind::Smooth);
    std::fs::remove_dir(&in_its_place).expect("nothing in it");
    let text = written(&again(app));
    assert!(text.contains("brush.clay:2 ") && text.contains("brush.smooth:2"), "{text}");
}

/// A size that only the lattice in place holds down is set by nobody, and the
/// one that was left stays in the file.
#[test]
fn a_size_held_down_by_the_lattice_is_not_written() {
    let places = Places::of_its_own("588-held-down");
    let path = places.config_file("tools.conf").expect("a settings folder");
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("making it");
    let most = crate::app::MAX_RADIUS_MM;
    let kept =
        format!("format = 1\nsizes = brush.clay:{most} brush.draw:3\nbrush.clay.strength = 0.3\n");
    std::fs::write(&path, &kept).expect("writing");
    let mut app = started(places);
    app.doc = hani_core::Document::from_volume(hani_core::Volume::new(0.05)).into();
    brush(&mut app, BrushKind::Clay);
    assert!(app.brush.radius < most, "nothing holds {most} down");
    brush(&mut app, BrushKind::Draw);
    assert_eq!(written(&again(app)), kept);
}

/// The sizes are written as another sculpt is opened, so that a run killed
/// there leaves neither its name with the last one's sizes nor the last one's
/// name with its own: whatever comes next, a net of it among them, has the
/// size of its own view.
#[test]
fn a_run_killed_after_an_open_leaves_no_size_to_the_wrong_sculpt() {
    let kept = Sculpts::new("588-killed");
    let next: [(&str, Does, f32); 3] = [
        ("the last one", |app, kept| open(app, &kept.first()), OF_THE_VIEW[0]),
        ("that one", |app, kept| open(app, &kept.second()), OF_THE_VIEW[1]),
        ("a net of it", |app, kept| recover(app, kept.second()), OF_THE_VIEW[1]),
    ];
    for (case, does, size) in next {
        let mut app = started(Places::of_its_own("588-killed-own"));
        open(&mut app, &kept.first());
        work(&mut app, 0.0);
        let mut app = again(app);
        open(&mut app, &kept.second());
        let text = written(&app);
        assert!(text.contains("second.hani") && !text.contains("first.hani"), "{text}");
        let mut app = killed(app);
        does(&mut app, &kept);
        assert_eq!(sizes(&mut app, case), [size; 3], "{case}");
    }
}

/// A size set on the starting ball, of a tool the sculpt has none of, is not
/// that sculpt's: opened in the same run or the next.
#[test]
fn a_size_set_on_the_ball_goes_to_no_sculpt() {
    let kept = Sculpts::new("588-ball-only");
    for a_run_later in [false, true] {
        let mut app = started(Places::of_its_own("588-ball-only-own"));
        open(&mut app, &kept.first());
        work(&mut app, 0.0);
        let mut app = again(app);
        brush(&mut app, BrushKind::Inflate);
        update(&mut app, Message::Brush(BrushMessage::Radius(8.0)));
        if a_run_later {
            app = again(app);
            assert_eq!(app.own(Owner::Brush(BrushKind::Inflate)).radius, 8.0, "on the ball");
        }
        open(&mut app, &kept.first());
        brush(&mut app, BrushKind::Inflate);
        assert_ne!(app.brush.radius, 8.0, "a run later: {a_run_later}");
        // The ones it was left with are there until the file has the ball's.
        let expected = if a_run_later { [OF_THE_VIEW[0]; 3] } else { LEFT };
        assert_eq!(sizes(&mut app, "the sculpt's"), expected, "a run later: {a_run_later}");
    }
}

/// The workbench is no other document: a size set on it, and the application
/// killed there, is the sculpt's behind it.
#[test]
fn a_size_set_on_the_workbench_is_the_sculpts_behind_it() {
    let kept = Sculpts::new("588-bench");
    let mut app = started(Places::of_its_own("588-bench-own"));
    open(&mut app, &kept.first());
    update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
    update(&mut app, Message::Brush(BrushMessage::Radius(1.5)));
    assert!(app.on_the_bench());
    // Not closed, which leaves the bench first.
    let mut app = started(app.places.clone());
    open(&mut app, &kept.first());
    assert_eq!(app.brush.radius, 1.5);
}

/// A file named from the folder the application was started in, as on a
/// command line, is the same sculpt as under its whole path.
#[test]
fn a_sculpt_is_one_from_whatever_folder_it_is_named() {
    let mut app = started(Places::of_its_own("588-name"));
    app.project_path = Some(PathBuf::from("a.hani"));
    let whole = std::env::current_dir().expect("a folder").join("a.hani");
    assert!(matches!(app.sizes_for(Comes::Opened(&whole)), SizesFor::Same));
    let other = whole.with_file_name("b.hani");
    assert!(matches!(app.sizes_for(Comes::Opened(&other)), SizesFor::Afresh));
}

/// The file of the sculpt opened by another name: through `..`, a link to its
/// folder, or a link to itself. The sizes are there, and opened so again they
/// stay.
#[test]
fn a_sculpt_is_one_by_whatever_road_it_is_opened() {
    let kept = Sculpts::new("588-roads");
    std::fs::create_dir(kept.folder.join("within")).expect("a folder");
    let round = kept.folder.join("within").join("..").join("first.hani");
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut roads = vec![round];
    #[cfg(unix)]
    let links = Scratch::new("588-links");
    #[cfg(unix)]
    for (name, to) in [("folder", kept.folder.join("")), ("link.hani", kept.first())] {
        std::os::unix::fs::symlink(to, links.join(name)).expect("a link");
        let road = links.join(name);
        roads.push(if name == "folder" { road.join("first.hani") } else { road });
    }
    for road in roads {
        let case = format!("{}", road.display());
        let mut app = started(Places::of_its_own("588-roads-own"));
        open(&mut app, &kept.first());
        work(&mut app, 0.0);
        let mut app = again(app);
        open(&mut app, &road);
        assert_eq!(sizes(&mut app, &case), LEFT, "{case}");
        work(&mut app, 1.0);
        open(&mut app, &kept.first());
        assert_eq!(sizes(&mut app, &case), LEFT.map(|size| size + 1.0), "{case}, again");
    }
}

/// A tool whose size went with its sculpt has its falloff and its strength in
/// the next run, and starts at the size in hand as it is taken up there.
#[test]
fn a_tool_whose_size_is_gone_starts_at_the_size_in_hand_a_run_later() {
    let mut app = started(Places::of_its_own("588-gone"));
    work(&mut app, 0.0);
    app.unsaved = false;
    update(&mut app, Message::Document(DocumentMessage::NewSculpt));
    let mut app = again(app);
    update(&mut app, Message::Brush(BrushMessage::Radius(7.0)));
    assert_eq!(sizes(&mut app, "a run later"), [7.0; 3]);
}

/// The size a tool was left at on a sculpt, there again as it is opened, is
/// set by no hand: the kept brush in hand is not changed by it, as it is not
/// by the size of a file's view.
#[test]
fn a_size_that_comes_back_with_its_sculpt_is_no_change_of_the_brush() {
    let kept = Sculpts::new("588-no-change");
    let mut app = started(Places::of_its_own("588-no-hand"));
    open(&mut app, &kept.first());
    // Plain Clay is left at one size, and a kept brush of its kind has another.
    brush(&mut app, BrushKind::Clay);
    update(&mut app, Message::Brush(BrushMessage::Radius(1.0)));
    keep_as(&mut app, "My clay");
    update(&mut app, Message::Brush(BrushMessage::Radius(5.0)));
    update(&mut app, Message::Keep(KeepMessage::Save));
    let mut app = again(app);
    take(&mut app, "My clay");
    let in_hand = |app: &Hani| (app.brush.radius, app.taken_up().expect("My clay").changed);
    assert_eq!(in_hand(&app), (5.0, false));
    open(&mut app, &kept.first());
    assert_eq!(in_hand(&app), (1.0, false));
}

/// A size a file brings, or a mesh sets, is for the model that comes, and
/// *Scale with model* does not make it another by the model that went.
#[test]
fn scale_with_model_leaves_a_size_that_came_with_the_model() {
    let kept = Sculpts::new("588-dynamic");
    let mut app = started(Places::of_its_own("588-dynamic-own"));
    open(&mut app, &kept.first());
    work(&mut app, 0.0);
    let mut app = again(app);
    update(&mut app, Message::Brush(BrushMessage::DynamicRadius(true)));
    // A model twice as large in place, measured as a frame measures it.
    let twice = crate::app::MODEL_RADIUS_MM * 2.0;
    app.doc.active_volume_mut().seed_sphere(glam::Vec3::ZERO, twice);
    app.doc.active_volume_mut().mark_everything_dirty();
    app.remesh_dirty();
    open(&mut app, &kept.first());
    app.remesh_dirty();
    assert_eq!(sizes(&mut app, "its own file"), LEFT);
    open(&mut app, &kept.second());
    app.remesh_dirty();
    assert_eq!(app.brush.radius, OF_THE_VIEW[1]);
    import(&mut app);
    app.remesh_dirty();
    assert_eq!(app.brush.radius, 12.0 / 20.0);
}

/// The model in place made `by` times as large, measured as a frame does.
fn grown(app: &mut Hani, by: f32) {
    let was = app.model_radius;
    let volume = app.doc.active_volume_mut();
    volume.seed_sphere(glam::Vec3::ZERO, crate::app::MODEL_RADIUS_MM * by);
    volume.mark_everything_dirty();
    app.remesh_dirty();
    assert!((app.model_radius / was - by).abs() < 0.01, "{} from {was}", app.model_radius);
}

/// *Scale with model* is kept as well (issue 454), so it is on from the first
/// measure of a start: no size is made another by the ball of the start, by
/// the sculpt that comes in its place, or by the ball that goes.
#[test]
fn sizes_left_with_scale_with_model_on_are_there_in_the_next_run() {
    let cases: [(&str, Does, Option<f32>); 5] = [
        ("nothing", |_, _| {}, None),
        ("the same sculpt", |app, kept| open(app, &kept.first()), None),
        (
            "the same sculpt after an update",
            |app, kept| app.resume(kept.first(), web_time::Instant::now()),
            None,
        ),
        ("another", |app, kept| open(app, &kept.second()), Some(OF_THE_VIEW[1])),
        (
            "another, and the same again",
            |app, kept| {
                open(app, &kept.second());
                open(app, &kept.first());
            },
            Some(OF_THE_VIEW[0]),
        ),
    ];
    let kept = Sculpts::new("588-scaled");
    // The first of them is not the size of the ball of a start.
    let mut large = app_of_its_own();
    grown(&mut large, 1.5);
    update(&mut large, Message::Brush(BrushMessage::Radius(OF_THE_VIEW[0])));
    large.save_project(&kept.first());
    for (case, does, all) in cases {
        let mut app = started(Places::of_its_own("588-scaled-own"));
        update(&mut app, Message::Brush(BrushMessage::DynamicRadius(true)));
        open(&mut app, &kept.first());
        work(&mut app, 0.0);
        let mut app = again(app);
        assert!(app.settings.get(&crate::settings::DYNAMIC_RADIUS), "it is not kept");
        app.remesh_dirty();
        does(&mut app, &kept);
        app.remesh_dirty();
        assert_eq!(sizes(&mut app, case), all.map_or(LEFT, |size| [size; 3]), "{case}");
    }
}

/// Of a model that grew, the sizes grown with it are what the next run has.
#[test]
fn sizes_that_grew_with_the_model_are_kept_as_they_became() {
    let kept = Sculpts::new("588-grown");
    let path = kept.first();
    let mut app = started(Places::of_its_own("588-grown-own"));
    update(&mut app, Message::Brush(BrushMessage::DynamicRadius(true)));
    open(&mut app, &path);
    work(&mut app, 0.0);
    grown(&mut app, 1.5);
    let became = sizes(&mut app, "grown");
    for (now, was) in became.into_iter().zip(LEFT) {
        assert!((now / was - 1.5).abs() < 0.01, "{was} became {now}");
    }
    app.save_project(&path);
    let mut app = again(app);
    open(&mut app, &path);
    app.remesh_dirty();
    assert_eq!(sizes(&mut app, "a run later"), became);
}

/// A tool that was never set starts at one size whether *Scale with model* is
/// on or not: the ball of a start is no model that grew.
#[test]
fn a_start_with_scale_with_model_on_scales_nothing() {
    let sizes_of = |scales: bool| {
        let mut app = started(Places::of_its_own("588-first"));
        if scales {
            update(&mut app, Message::Brush(BrushMessage::DynamicRadius(true)));
        }
        let mut app = again(app);
        app.remesh_dirty();
        let of_each: Vec<f32> = app.every_own().into_iter().map(|(_, own)| own.radius).collect();
        (app.brush.radius, app.model_radius, of_each)
    };
    assert_eq!(sizes_of(true), sizes_of(false));
}

/// A start and a close with nothing done between write no file, with *Scale
/// with model* on as well, and with the question of a close answered.
#[test]
fn a_start_and_a_close_write_nothing() {
    for asks in [false, true] {
        let mut app = started(Places::of_its_own("588-quiet"));
        update(&mut app, Message::Brush(BrushMessage::DynamicRadius(true)));
        work(&mut app, 0.0);
        let mut app = again(app);
        app.remesh_dirty();
        update(&mut app, Message::Frame);
        assert_eq!(app.settings_due(), None, "something is to be written");
        let files = ["tools.conf", "settings.conf"].map(|name| {
            let path = app.places.config_file(name).expect("a settings folder");
            std::fs::remove_file(&path).expect("kept by the run before");
            path
        });
        app.unsaved = asks;
        update(
            &mut app,
            Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())),
        );
        if asks {
            assert!(app.confirm.is_some(), "it did not ask");
            update(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));
        }
        assert!(app.is_leaving());
        for path in files {
            assert!(!path.exists(), "{} was written, asks: {asks}", path.display());
        }
    }
}

/// A sculpt's first save, where it is the answer to the question of a close,
/// is what gives it a name: the sizes are that file's in the next run. A new
/// build reads them as it starts, while this window is still there, and finds
/// them so.
#[test]
fn the_save_that_answers_a_close_says_whose_the_sizes_are() {
    for restarts in [false, true] {
        let scratch = Scratch::new("588-answer");
        let path = scratch.join("first.hani");
        let mut app = started(Places::of_its_own("588-answer-own"));
        with_an_update(&mut app, &scratch);
        let at_the_start = Rc::new(RefCell::new(None));
        let (read, conf) = (Rc::clone(&at_the_start), file(&app));
        app.restart.start = Box::new(move |_| {
            *read.borrow_mut() = Some(std::fs::read_to_string(&conf).expect("the sizes"));
            Ok(())
        });
        work(&mut app, 0.0);
        app.unsaved = true;
        let id = iced::window::Id::unique();
        if restarts {
            app.restart.install = Install::UnderWay { name: "build 2".to_string() };
            update(&mut app, Message::Update(UpdateMessage::Installed(id, Ok(2))));
        } else {
            update(&mut app, Message::TitleBar(TitleBarMessage::CloseRequested(id)));
        }
        assert!(app.confirm.is_some(), "it did not ask: {}", app.status);
        update(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Save)));
        update(&mut app, Message::Save(SaveMessage::ThenContinue(Some(path.clone()))));
        drop(app.settle_saves());
        assert!(app.is_leaving(), "{}", app.status);
        let started_with = at_the_start.take();
        assert_eq!(started_with, restarts.then(|| written(&app)), "restarts: {restarts}");

        let mut app = started(app.places.clone());
        open(&mut app, &path);
        assert_eq!(sizes(&mut app, "named at the close"), LEFT, "restarts: {restarts}");
    }
}

/// What cannot be used of the file is as if it were not there, a number out
/// of range is held to it, and what another build wrote of a tool this one
/// does not know is still there when the file is written.
#[test]
fn a_file_with_nonsense_in_it() {
    let places = Places::of_its_own("588-nonsense");
    let path = places.config_file("tools.conf").expect("a settings folder");
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("making it");
    let lines = [
        "format = 1",
        "sizes = mask:0 brush.clay:1e9 brush.smooth:2 brush.inflate:NaN paint.wash:x : a:b:c \
         brush.twist:3",
        "brush.draw.falloff = hello",
        "brush.clay.falloff = sharp",
        "brush.clay.plateau = 9",
        "brush.clay.strength = 77",
        "brush.smooth.strength = NaN",
        "brush.pinch.falloff = Finch",
        "brush.pinch.strength = 0.5",
        "mask.strength = -3",
        "mask.plateau = 0.25",
        "mask.falloff = Round",
        // A touch has the curves alone.
        "paint.wash.falloff = Round",
        "brush.twist.falloff = Sharp",
        "finch = 3",
        "",
    ];
    std::fs::write(&path, lines.join("\n")).expect("writing");
    let bare = started(Places::of_its_own("588-bare"));
    let mut app = started(places);
    let owner = Owner::Brush;
    let size = |app: &Hani, owner| app.own(owner).radius;
    assert_eq!(size(&app, Owner::Mask), crate::app::MIN_RADIUS_MM);
    assert_eq!(size(&app, owner(BrushKind::Clay)), crate::app::MAX_RADIUS_MM);
    assert_eq!(size(&app, owner(BrushKind::Smooth)), 2.0);
    assert_eq!(size(&app, owner(BrushKind::Inflate)), bare.brush.radius);
    let pinch = owner(BrushKind::Pinch);
    assert_eq!(shares(&app, pinch), (shares(&bare, pinch).0, 0.5));
    let wash = Owner::Paint(super::super::Bench::Painting, PaintTouch::Wash);
    assert_eq!(shares(&app, wash), shares(&bare, wash));
    let untouched = [BrushKind::Draw, BrushKind::Smooth, BrushKind::Inflate];
    for kind in untouched {
        assert_eq!(shares(&app, owner(kind)), shares(&bare, owner(kind)), "{kind:?}");
    }
    let clay = Profile { shape: Shape::Sharp, plateau: crate::app::studio::plateau_within(9.0) };
    let most = crate::app::most_strength(BrushKind::Clay);
    assert_eq!(shares(&app, owner(BrushKind::Clay)), (clay, most));
    let mask = Profile { shape: Shape::Round, plateau: 0.25 };
    assert_eq!(shares(&app, Owner::Mask), (mask, MIN_STRENGTH));
    // The largest there is, held to what the lattice in place allows as the
    // tool is taken up.
    brush(&mut app, BrushKind::Clay);
    assert_eq!(app.brush.radius, app.fitted(f32::MAX));

    update(&mut app, Message::Brush(BrushMessage::Radius(1.5)));
    let text = written(&app);
    for kept in ["brush.twist:3", "brush.twist.falloff = Sharp", "finch = 3"] {
        assert!(text.contains(kept), "{kept} is gone:\n{text}");
    }
    assert!(text.contains("brush.clay:1.5"), "{text}");
    // And with the sculpt in place that the sizes were kept with.
    let kept = Sculpts::new("588-of-nonsense");
    app.save_project(&kept.first());
    let mut app = again(app);
    open(&mut app, &kept.first());
    brush(&mut app, BrushKind::Clay);
    update(&mut app, Message::Brush(BrushMessage::Radius(1.25)));
    let text = written(&app);
    assert!(text.contains("brush.clay:1.25") && text.contains("brush.twist:3"), "{text}");
    // They were of that sculpt, and another has none.
    open(&mut app, &kept.second());
    assert!(!written(&app).contains("brush.twist:3"), "{}", written(&app));
}

/// A start and a close write nothing. A tool taken up that the file has
/// nothing of is written whole, once; of one it has a line of, what is set and
/// nothing else, so that a value this build cannot read stays as it is.
#[test]
fn a_tool_with_a_line_has_only_what_is_set_written() {
    let take_up = |app: &mut Hani| {
        for kind in TOOLS {
            brush(app, kind);
        }
        update(app, Message::RailChosen(Rail::Mask));
    };
    let mut app = again(started(Places::of_its_own("588-nothing")));
    assert_eq!(written(&app), "", "a start and a close");
    take_up(&mut app);
    let mut app = again(app);
    let text = written(&app);
    for tool in ["brush.clay", "brush.smooth", "mask"] {
        for value in ["falloff", "plateau", "strength"] {
            assert!(text.contains(&format!("\n{tool}.{value} = ")), "{tool}.{value}:\n{text}");
        }
        assert!(text.contains(&format!("{tool}:")), "the size of {tool}:\n{text}");
    }
    // The tool of every start, which has its own numbers there without one.
    assert!(!text.contains("brush.draw."), "{text}");
    take_up(&mut app);
    assert_eq!(written(&again(app)), text, "taken up again");

    let places = Places::of_its_own("588-unread");
    let path = places.config_file("tools.conf").expect("a settings folder");
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("making it");
    let kept = "format = 1\nbrush.draw.falloff = Finch\nbrush.draw.plateau = 0\n\
                brush.clay.falloff = Finch\nmask.strength = lots\n";
    std::fs::write(&path, kept).expect("writing");
    // But for the row of the sizes, and for Smooth, which it has nothing of.
    let of_the_others = |app: &Hani| {
        let of_it = |line: &&str| !line.starts_with("sizes") && !line.starts_with("brush.smooth");
        written(app).split_inclusive('\n').filter(of_it).collect::<String>()
    };
    let mut app = again(started(places));
    assert_eq!(written(&app), kept, "a start and a close");
    take_up(&mut app);
    let mut app = again(app);
    assert_eq!(of_the_others(&app), kept);
    for kind in [BrushKind::Draw, BrushKind::Clay] {
        brush(&mut app, kind);
        update(&mut app, Message::Brush(BrushMessage::Strength(0.31)));
    }
    update(&mut app, Message::RailChosen(Rail::Mask));
    update(&mut app, Message::Brush(BrushMessage::Falloff(FalloffCurve::Sharp)));
    let text = of_the_others(&again(app));
    let lines = "brush.draw.strength = 0.31\nbrush.clay.strength = 0.31\nmask.falloff = Sharp\n";
    assert_eq!(text, format!("{kept}{lines}"));
}

/// The first value set on a tool has its others written with it: the ones it
/// started with are the ones of the tool in hand then, which is another by the
/// next start.
#[test]
fn a_tool_set_for_the_first_time_is_kept_whole() {
    let mut app = started(Places::of_its_own("588-whole"));
    update(&mut app, Message::Brush(BrushMessage::Falloff(FalloffCurve::Sharp)));
    brush(&mut app, BrushKind::Clay);
    assert_eq!(app.brush.falloff, FalloffCurve::Sharp);
    update(&mut app, Message::Brush(BrushMessage::Strength(0.31)));
    brush(&mut app, BrushKind::Draw);
    update(&mut app, Message::Brush(BrushMessage::Falloff(FalloffCurve::Linear)));
    let mut app = again(app);
    brush(&mut app, BrushKind::Clay);
    assert_eq!((app.brush.falloff, app.brush.strength), (FalloffCurve::Sharp, 0.31));
}

/// A file of a later format is neither read nor written over.
#[test]
fn a_file_of_a_later_format_is_left_alone() {
    let places = Places::of_its_own("588-later");
    let path = places.config_file("tools.conf").expect("a settings folder");
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("making it");
    let later = "format = 2\nsizes = brush.draw:9\n";
    std::fs::write(&path, later).expect("writing");
    let mut app = started(places);
    assert_ne!(app.brush.radius, 9.0);
    work(&mut app, 0.0);
    let app = again(app);
    assert_eq!(written(&app), later);
}

/// What a number's slider sends for a step: the step, and its release owed.
fn step(key: &'static str, step: Message) -> Message {
    Message::Field(FieldMessage::Set(
        key.into(),
        Box::new(step),
        Release::Owed(Box::new(Message::Brush(BrushMessage::NumberReleased))),
    ))
}

/// The file is written once a slider, a drag of S or a value entered is done,
/// and not at a step of one, nor for a press on the canvas; what a bracket
/// key held left is there after the next thing done, or once it is still.
#[test]
fn the_file_is_written_when_a_change_is_finished() {
    let mut app = started(Places::of_its_own("588-when"));
    brush(&mut app, BrushKind::Clay);
    let mut last = written(&app);
    for (key, moves) in [
        (
            RADIUS_KEY,
            [Message::Brush(BrushMessage::Radius(2.0)), Message::Brush(BrushMessage::Radius(2.5))],
        ),
        (
            STRENGTH_KEY,
            [
                Message::Brush(BrushMessage::Strength(0.3)),
                Message::Brush(BrushMessage::Strength(0.35)),
            ],
        ),
    ] {
        for moved in moves {
            update(&mut app, step(key, moved));
            update(&mut app, Message::Frame);
            assert_eq!(written(&app), last, "{key}: a step wrote");
        }
        update(&mut app, Message::Field(FieldMessage::Released(key.into())));
        let now = written(&app);
        assert_ne!(now, last, "{key} let go was not written");
        assert_eq!(app.settings_due(), None, "{key} is to be written twice");
        last = now;
    }
    // A stroke pays what a wheel over a slider owes, and waits for no disk.
    update(&mut app, step(RADIUS_KEY, Message::Brush(BrushMessage::Radius(3.0))));
    press(&mut app, centre_of_viewport());
    release(&mut app);
    assert_eq!(app.brush.radius, 3.0);
    assert_eq!(written(&app), last, "a press on the canvas wrote");

    let size = |app: &Hani| started(app.places.clone()).own(Owner::Brush(BrushKind::Clay)).radius;
    drag_holding(&mut app, "s");
    assert_ne!(app.brush.radius, 3.0);
    assert_eq!(size(&app), app.brush.radius, "the S drag");

    let before = written(&app);
    key_down(&mut app, "[");
    key_down(&mut app, "[");
    assert_eq!(written(&app), before, "a bracket key held wrote");
    update(&mut app, Message::RailChosen(Rail::Mask));
    assert_eq!(size(&app), app.own(Owner::Brush(BrushKind::Clay)).radius, "the bracket keys");

    // And with nothing done after them, once they are still, or by a close.
    brush(&mut app, BrushKind::Clay);
    for bracket in ["[", "]"] {
        key_down(&mut app, bracket);
        key_down(&mut app, bracket);
        assert_ne!(size(&app), app.brush.radius);
        still(&mut app);
        assert_eq!(size(&app), app.brush.radius, "{bracket}, once it is still");
        assert_eq!(app.settings_due(), None);
    }
    key_down(&mut app, "[");
    assert_ne!(size(&app), app.brush.radius);
    drop(app.flush_settings());
    assert_eq!(size(&app), app.brush.radius, "at a close");
}

/// The time it takes for what was changed to be still.
fn still(app: &mut Hani) {
    let due = app.settings_due().expect("nothing is to be written");
    app.keep_what_is_still(due);
}

/// A tool only taken up, by what finishes no change (a click on one does), is
/// on the disk once that has been still, and says nothing over what another
/// copy set on it meanwhile.
#[test]
fn a_tool_only_taken_up_is_written_once_it_is_still() {
    let numbers = |places: Places| started(places).own(Owner::Brush(BrushKind::Smooth));
    for other_copy in [false, true] {
        let mut app = started(Places::of_its_own("588-letter"));
        brush(&mut app, BrushKind::Clay);
        let before = written(&app);
        app.brush.kind = BrushKind::Smooth;
        update(&mut app, Message::Frame);
        assert_eq!(written(&app), before, "a frame waited for the disk");
        if other_copy {
            let mut other = started(app.places.clone());
            brush(&mut other, BrushKind::Smooth);
            update(&mut other, Message::Brush(BrushMessage::Strength(0.15)));
        }
        still(&mut app);
        let own = numbers(app.places.clone());
        let here = app.own(Owner::Brush(BrushKind::Smooth));
        assert_eq!(own.radius, here.radius, "another copy: {other_copy}");
        assert_eq!(own.strength, if other_copy { 0.15 } else { here.strength });
    }
}

/// That the tools' file is not kept is on the status bar as the settings' is.
#[test]
fn a_tools_file_that_is_not_kept_is_on_the_status_bar() {
    let mut app = started(Places::of_its_own("588-in-the-way"));
    brush(&mut app, BrushKind::Clay);
    let path = file(&app);
    std::fs::remove_file(&path).expect("kept as it was taken up");
    std::fs::create_dir(&path).expect("a folder in the way");
    key_down(&mut app, "[");
    let line = app.status.to_string();
    still(&mut app);
    // It is tried again by the clock, and not at every message that ends one.
    let again = app.settings_due();
    update(&mut app, Message::RailChosen(Rail::Brush));
    assert_eq!(app.settings_due(), again, "a message with nothing changed tried it");
    assert!(app.not_kept().is_some_and(|words| words.contains("tools.conf")));
    assert_eq!(app.status.to_string(), line);
    std::fs::remove_dir(&path).expect("the folder goes");
    still(&mut app);
    assert_eq!(app.not_kept(), None);
    let size = started(app.places.clone()).own(Owner::Brush(BrushKind::Clay)).radius;
    assert_eq!(size, app.brush.radius);
}

/// A sculpt saved under another name gives the sizes that name at a close,
/// though nothing was done after it.
#[test]
fn a_close_gives_the_sizes_the_name_the_sculpt_was_saved_under() {
    let kept = Sculpts::new("588-renamed");
    let mut app = started(Places::of_its_own("588-renamed-own"));
    open(&mut app, &kept.first());
    work(&mut app, 0.0);
    let renamed = kept.folder.join("renamed.hani");
    app.save_project(&renamed);
    drop(app.flush_settings());
    let mut app = started(app.places.clone());
    open(&mut app, &renamed);
    assert_eq!(sizes(&mut app, "renamed"), LEFT);
}

/// The size, the strength and the flat middle, wherever they are drawn, owe a
/// release: without it a step is written as it is made.
#[test]
fn each_slider_of_a_tools_numbers_owes_a_release() {
    let mut app = started(Places::of_its_own("588-owes"));
    app.expanded = [true; crate::app::PanelSection::ALL.len()];
    let drawn = crate::ui::numbers_drawn_by(|| {
        (app.context_bar_items(), app.dock_blocks(app.desk.now, DockTab::Tool))
    });
    for key in [RADIUS_KEY, STRENGTH_KEY, "studio.plateau"] {
        let of: Vec<_> = drawn.iter().filter(|number| number.key == key).collect();
        assert!(!of.is_empty(), "{key} is not drawn");
        assert!(of.iter().all(|number| number.owes), "{key}");
    }
}

/// Two copies running: each writes the tools it changed, and what the other
/// said of its own stays.
#[test]
fn two_copies_keep_what_each_changed() {
    let mut app = started(Places::of_its_own("588-two"));
    work(&mut app, 0.0);
    let mut one = again(app);
    let mut two = started(one.places.clone());
    brush(&mut one, BrushKind::Clay);
    update(&mut one, Message::Brush(BrushMessage::Strength(0.71)));
    brush(&mut two, BrushKind::Smooth);
    update(&mut two, Message::Brush(BrushMessage::Strength(0.61)));
    update(
        &mut one,
        Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())),
    );
    update(
        &mut two,
        Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())),
    );
    let app = started(two.places.clone());
    let strength = |kind| app.own(Owner::Brush(kind)).strength;
    assert_eq!((strength(BrushKind::Clay), strength(BrushKind::Smooth)), (0.71, 0.61));
    // And of one tool, each its own value; the one that only took it up, none.
    let mut one = started(app.places.clone());
    let mut two = started(app.places.clone());
    let mut idle = started(app.places.clone());
    for copy in [&mut one, &mut two, &mut idle] {
        brush(copy, BrushKind::Clay);
    }
    update(&mut one, Message::Brush(BrushMessage::Strength(0.51)));
    update(&mut two, Message::Brush(BrushMessage::Falloff(FalloffCurve::Wide)));
    for mut copy in [one, two, idle] {
        update(
            &mut copy,
            Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())),
        );
    }
    let clay = started(app.places.clone()).own(Owner::Brush(BrushKind::Clay));
    assert_eq!((clay.strength, clay.falloff), (0.51, FalloffCurve::Wide));
}

/// The same of a tool the file had nothing of as the copies started: the first
/// to take it up has it written whole, and the others say of it only what was
/// set on them, whichever is written last. A copy that takes up a second tool
/// has a place written for that one, and says nothing over the first's size;
/// a size set by another copy after it takes the place away.
#[test]
fn copies_that_take_up_a_new_tool_keep_what_each_set() {
    for order in [[0, 1, 2], [2, 1, 0], [1, 2, 0]] {
        let places = Places::of_its_own("588-two-new");
        let mut copies = [(); 3].map(|()| started(places.clone()));
        for at in order {
            let copy = &mut copies[at];
            brush(copy, BrushKind::Clay);
            match at {
                0 => {
                    update(copy, Message::Brush(BrushMessage::Radius(2.0)));
                    update(copy, Message::Brush(BrushMessage::Strength(0.71)));
                }
                1 => update(copy, Message::Brush(BrushMessage::Falloff(FalloffCurve::Wide))),
                _ => brush(copy, BrushKind::Smooth),
            }
            update(
                copy,
                Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())),
            );
        }
        let next = started(places);
        let clay = next.own(Owner::Brush(BrushKind::Clay));
        let left = (clay.radius, clay.strength, clay.falloff);
        assert_eq!(left, (2.0, 0.71, FalloffCurve::Wide), "{order:?}");
        // The sizes are one row, and a copy that sets one writes its own.
        let text = written(&next);
        assert_eq!(text.contains("brush.smooth:"), order[2] == 2, "{order:?}: {text}");
    }
}

/// An application that read none of the last run's numbers, which a replay's
/// is, writes none of its own.
#[test]
fn an_application_that_read_none_writes_none() {
    let mut app = app_of_its_own();
    work(&mut app, 0.0);
    update(
        &mut app,
        Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())),
    );
    assert_eq!(written(&app), "");
}

/// A replay, and the recording it is of, start at the palette's numbers and
/// leave none, whatever the last run left.
#[test]
fn a_replay_and_a_recording_start_as_the_palette_has_it() {
    let bare = started(Places::of_its_own("588-asked-bare"));
    let mut app = started(Places::of_its_own("588-asked"));
    work(&mut app, 0.0);
    let app = again(app);
    let text = written(&app);
    let draw = Owner::Brush(BrushKind::Draw);
    assert_ne!(app.own(draw), bare.own(draw));
    for asked in ["HANI_REPLAY", "HANI_RECORD"] {
        let mut app = app_over(app.places.clone());
        app.page = None;
        app.tools_at_start(|key| (key == asked).then(|| "strokes.txt".into()));
        assert_eq!(app.own(draw), bare.own(draw), "{asked}");
        work(&mut app, 4.0);
        update(
            &mut app,
            Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())),
        );
        assert_eq!(written(&app), text, "{asked}");
    }
}

/// A kept brush of Draw's kind in hand gives plain Draw nothing: it is what it
/// was left at in the next run, and is not said to be changed, whether the
/// kept brush was in hand at the close, under the mask, or put by for Clay.
#[test]
fn a_kept_brush_in_hand_leaves_the_plain_tool_as_it_was() {
    let left_by: [fn(&mut Hani); 3] = [
        |_| {},
        |app| update(app, Message::RailChosen(Rail::Mask)),
        |app| brush(app, BrushKind::Clay),
    ];
    for (case, leave) in left_by.into_iter().enumerate() {
        let mut app = started(Places::of_its_own("588-mine"));
        update(&mut app, Message::Brush(BrushMessage::Radius(5.0)));
        update(&mut app, Message::Brush(BrushMessage::Strength(0.8)));
        update(&mut app, Message::Brush(BrushMessage::Falloff(FalloffCurve::Sharp)));
        update(&mut app, Message::Studio(StudioMessage::PlateauChanged(0.4)));
        keep_as(&mut app, "My draw");
        take(&mut app, "Draw");
        update(&mut app, Message::Brush(BrushMessage::Radius(1.5)));
        update(&mut app, Message::Brush(BrushMessage::Strength(0.33)));
        update(&mut app, Message::Brush(BrushMessage::Falloff(FalloffCurve::Smooth)));
        update(&mut app, Message::Studio(StudioMessage::PlateauChanged(0.0)));
        update(&mut app, Message::Keep(KeepMessage::Save));
        take(&mut app, "My draw");
        assert_eq!((app.brush.radius, app.brush.strength), (5.0, 0.8));
        // Changed in hand, which is the kept brush's change and not Draw's.
        update(&mut app, Message::Brush(BrushMessage::Strength(0.7)));
        update(&mut app, Message::Brush(BrushMessage::Radius(6.0)));
        leave(&mut app);
        let app = again(app);
        let taken = app.taken_up().expect("Draw");
        assert_eq!((taken.preset.name.as_str(), taken.changed), ("Draw", false), "{case}");
        let numbers = (app.brush.radius, app.brush.strength, app.brush.falloff, app.studio.plateau);
        assert_eq!(numbers, (1.5, 0.33, FalloffCurve::Smooth, 0.0), "{case}");
    }
}

/// A kept brush whose size, cross-section and strength are its own: put by
/// under the mask at a close, it is what it was when it is taken up in the
/// next run, and is not said to be changed. Its family's own tool is as it
/// was before the brush was kept.
#[test]
fn a_kept_brush_is_itself_in_the_next_run() {
    let mut app = started(Places::of_its_own("588-kept-brush"));
    brush(&mut app, BrushKind::Clay);
    update(&mut app, Message::Brush(BrushMessage::Radius(2.5)));
    update(&mut app, Message::Brush(BrushMessage::Strength(0.42)));
    update(&mut app, Message::Studio(StudioMessage::RoundChosen));
    keep_as(&mut app, "My clay");
    update(&mut app, Message::Brush(BrushMessage::Strength(0.77)));
    update(&mut app, Message::Keep(KeepMessage::Save));
    update(&mut app, Message::RailChosen(Rail::Mask));
    update(&mut app, Message::Brush(BrushMessage::Strength(0.9)));
    update(&mut app, Message::Brush(BrushMessage::Falloff(FalloffCurve::Wide)));
    let mut app = again(app);
    let clay = (Profile { shape: Shape::Round, plateau: 0.0 }, 0.42);
    assert_eq!(app.own(Owner::Brush(BrushKind::Clay)).radius, 2.5);
    assert_eq!(shares(&app, Owner::Brush(BrushKind::Clay)), clay);
    // Its family's own button takes Clay up; the palette, the kept brush.
    brush(&mut app, BrushKind::Clay);
    update(&mut app, Message::Brush(BrushMessage::Strength(0.11)));
    take(&mut app, "My clay");
    let taken = app.taken_up().expect("a kept brush");
    assert_eq!((taken.preset.name.as_str(), taken.changed), ("My clay", false));
    assert_eq!((app.brush.radius, app.brush.strength), (2.5, 0.77));
}

/// Draw as it was left is in hand at the start, and is said to be changed
/// where its kept brush says another number, and only there; and *Revert*
/// gives that one.
#[test]
fn the_tool_in_hand_at_a_start_is_as_it_was_left() {
    let in_hand = |app: &Hani| {
        let taken = app.taken_up().expect("Draw");
        (app.brush.radius, app.brush.strength, taken.changed)
    };
    let mut app = started(Places::of_its_own("588-in-hand"));
    assert!(!in_hand(&app).2, "a first start says its brush is changed");
    // The palette's Draw says no size and no strength.
    update(&mut app, Message::Brush(BrushMessage::Radius(2.5)));
    update(&mut app, Message::Brush(BrushMessage::Strength(0.13)));
    let mut app = again(app);
    assert_eq!(in_hand(&app), (2.5, 0.13, false));
    // And kept at another, it says both.
    update(&mut app, Message::Brush(BrushMessage::Radius(1.5)));
    update(&mut app, Message::Brush(BrushMessage::Strength(0.33)));
    update(&mut app, Message::Keep(KeepMessage::Save));
    let mut app = again(app);
    assert_eq!(in_hand(&app), (1.5, 0.33, false));
    update(&mut app, Message::Brush(BrushMessage::Radius(3.5)));
    update(&mut app, Message::Brush(BrushMessage::Strength(0.23)));
    let mut app = again(app);
    assert_eq!(in_hand(&app), (3.5, 0.23, true));
    update(&mut app, Message::Keep(KeepMessage::Revert));
    assert_eq!(in_hand(&app), (1.5, 0.33, false));
    assert_eq!(in_hand(&again(app)), (1.5, 0.33, false));
}

/// Every tool has a name of its own in the file.
#[test]
fn no_two_tools_have_one_name() {
    let mut names: Vec<_> = Owner::every().map(Owner::name).collect();
    assert!(names.iter().all(|name| !name.is_empty() && !name.contains([' ', ':', '='])));
    let all = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), all);
}

/// A tool has a row for each value a control of it sets, wherever that is, and
/// for no other: what the surfaces draw live (`Hani::takes`) with it in hand.
#[test]
fn a_tool_has_a_row_for_what_its_controls_set() {
    let live = |on: Surfaces| [on.bar, on.card, on.dock].contains(&State::Live);
    let mut met: Vec<(Owner, [bool; 3])> = Vec::new();
    let mut meet = |app: &Hani| {
        let (takes, owners) = (app.takes(), app.owners());
        let falloff = live(takes.falloff.on);
        let whole = falloff && takes.falloff.offers == Edge::Profile;
        let weight = live(takes.weight.number.on) && takes.weight.shown != Weighs::Opacity;
        for (owner, set) in [
            (owners.falloff, [falloff, whole, false]),
            (owners.strength, [false, false, weight]),
            (owners.radius, [false; 3]),
        ] {
            match met.iter_mut().find(|(met, _)| *met == owner) {
                Some((_, by)) => *by = std::array::from_fn(|at| by[at] || set[at]),
                None => met.push((owner, set)),
            }
        }
    };
    for row in every_row() {
        meet(&set_up_in(started(Places::of_its_own("588-controls")), row));
    }
    // The paint brush in Sculpt.
    for touch in PaintTouch::ALL {
        let mut app = started(Places::of_its_own("588-controls-here"));
        update(&mut app, Message::RailChosen(Rail::Paint));
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(touch)));
        meet(&app);
    }
    for owner in Owner::every() {
        let (_, set) = met.iter().find(|(met, _)| *met == owner).expect("a tool never in hand");
        let has = [owner.has_a_falloff(), owner.has_a_flat_middle(), owner.has_a_strength()];
        assert_eq!(has, *set, "{owner:?}: falloff, flat middle, strength");
    }
}

/// A visit to the page: the application over the page's settings.
fn visit(page: &Rc<crate::settings::tests::in_page::Page>) -> Hani {
    let mut app = app_of_its_own();
    app.settings = crate::settings::tests::in_page::tab(page);
    app.page = None;
    app.tools_at_start(|_| None);
    app
}

/// The sculpt the browser keeps as `name` fetched and opened.
fn fetched(app: &mut Hani, name: &str) {
    use crate::app::{AfterFetch, ShelfMessage};
    let bytes = std::sync::Arc::new(app.project_bytes().expect("the bytes"));
    let found = crate::web::Found { bytes, stamp: crate::web::Stamp(1) };
    app.unsaved = false;
    let then = AfterFetch::Open { changes: 0 };
    let message = ShelfMessage::Fetched { name: name.into(), result: Ok(Some(found)), then };
    update(app, Message::Shelf(message));
    assert!(app.status.starts_with("opened"), "{}", app.status);
}

/// A sculpt the browser keeps is known again by its name there (issue 453):
/// opened first in the next visit, the sizes set on it are back; opened again
/// they stay; and over another they start afresh.
#[test]
fn a_sculpt_of_the_browsers_shelf_has_its_sizes_at_the_next_visit() {
    let page = Rc::default();
    let mut app = visit(&page);
    fetched(&mut app, "A on b");
    // The tool in hand has the size kept with the view. Clay's is the
    // settings' alone.
    let clays = |app: &mut Hani| {
        brush(app, BrushKind::Clay);
        let size = app.brush.radius;
        brush(app, BrushKind::Draw);
        size
    };
    brush(&mut app, BrushKind::Clay);
    update(&mut app, Message::Brush(BrushMessage::Radius(1.5)));
    brush(&mut app, BrushKind::Draw);
    update(&mut app, Message::Brush(BrushMessage::Radius(2.5)));
    fetched(&mut app, "A on b");
    assert_eq!(clays(&mut app), 1.5, "opened again");
    update(&mut app, Message::PageHidden);

    let mut app = visit(&page);
    fetched(&mut app, "A on b");
    assert_eq!((clays(&mut app), app.brush.radius), (1.5, 2.5), "at the next visit");

    let app = visit(&page);
    let is_afresh = |comes| matches!(app.sizes_for(comes), SizesFor::Afresh);
    assert!(is_afresh(Comes::Fetched("Another")));
    assert!(is_afresh(Comes::Opened(Path::new("A on b"))), "a file of the name");
}

/// A sculpt first stored after its sizes were set has them under its name, and
/// no longer under that of the file it was picked from.
#[test]
fn a_sculpt_stored_in_the_browser_takes_its_sizes_there() {
    use crate::app::ShelfMessage;
    let page = Rc::default();
    let mut app = visit(&page);
    update(&mut app, Message::Brush(BrushMessage::Radius(1.5)));
    app.project_path = Some(PathBuf::from("mine.hani"));
    // Under the name the file has.
    drop(app.shelf_save());
    let result = Ok(crate::web::Stamp(1));
    update(&mut app, Message::Shelf(ShelfMessage::Saved { name: "mine".into(), result }));
    assert!(app.shelf.is_kept_as("mine"));
    update(&mut app, Message::PageHidden);
    let app = visit(&page);
    assert!(matches!(app.sizes_for(Comes::Opened(Path::new("mine.hani"))), SizesFor::Afresh));
    assert!(matches!(app.sizes_for(Comes::Fetched("mine")), SizesFor::AsLeft(_)));
}

/// The sizes read back with the sculpt they are of, though its path or its name
/// has the words that come before one.
#[test]
fn a_sculpt_reads_back_whatever_it_is_called() {
    use crate::app::tool_own::written::{Home, Sizes};
    use crate::settings::Value as _;
    for home in [
        Home::File("/a on b/c kept as d on e.hani".into()),
        Home::Shelf("a on /b kept as c".into()),
        Home::Shelf("1/2 # 3".into()),
    ] {
        let sizes = Sizes::on(Some(home), [("mask".to_string(), 4.0)].into());
        assert_eq!(Sizes::parsed(&sizes.written()), Some(sizes));
    }
    // One that would not is no home.
    for name in ["", " a", "a\tb", "a\nformat = 2"] {
        let of = [("mask".to_string(), 4.0)];
        assert_eq!(Sizes::on(Some(Home::Shelf(name.into())), of.into()).sculpt(), None, "{name:?}");
    }
}
