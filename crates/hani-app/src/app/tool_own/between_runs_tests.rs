// SPDX-License-Identifier: AGPL-3.0-only

//! The tools' own numbers from one run to the next (issue 588), by the
//! messages a person's clicks and drags send, the application closed and
//! started over the same folders. What another document does to a kept brush
//! put by is in `app/names_that_outlive_tests.rs`.

use std::path::{Path, PathBuf};

use hani_core::brush::compound::{Profile, Shape};
use hani_core::testing::Scratch;
use hani_core::{BrushKind, FalloffCurve};
use proptest::prelude::*;
use proptest::test_runner::TestCaseResult;

use super::super::tool_own_tests::back_to_draw;
use super::super::{Hani, Own, Owner};
use super::{Comes, SizesFor};
use crate::app::MIN_STRENGTH;
use crate::app::context::{RADIUS_KEY, STRENGTH_KEY};
use crate::app::net::Net;
use crate::app::takes::takes_tests::{Row, every_row, set_up_in};
use crate::app::test_support::{
    app_of_its_own, app_over, centre_of_viewport, drag_holding, imported_with, key_down, press,
    release, update,
};
use crate::app::workbench::Piece;
use crate::message::{
    DockTab, ImportPayload, KeepMessage, Message, PaintTouch, Rail, StudioMessage,
    WorkbenchMessage, Workspace,
};
use crate::paths::Places;
use crate::ui::Release;

/// The application started over the folders of the last run, as `Hani::new`
/// starts it.
fn started(places: Places) -> Hani {
    let mut app = app_over(places);
    app.page = None;
    app.palette_at_start();
    app.tools_as_they_were_left();
    app
}

/// The window closed, and the application started again.
fn again(mut app: Hani) -> Hani {
    app.unsaved = false;
    update(&mut app, Message::CloseRequested(iced::window::Id::unique()));
    let places = app.places.clone();
    drop(app);
    started(places)
}

fn brush(app: &mut Hani, kind: BrushKind) {
    update(app, Message::WorkspaceChosen(Workspace::Sculpt));
    update(app, Message::RailChosen(Rail::Brush));
    update(app, Message::BrushKindChanged(kind));
}

fn file(app: &Hani) -> PathBuf {
    app.places.config_file("tools.conf").expect("a test's places have a settings folder")
}

/// What is in it, or nothing where it is not there.
fn written(app: &Hani) -> String {
    std::fs::read_to_string(file(app)).unwrap_or_default()
}

/// The cross-section and the strength `owner` has, as its stamp has them.
fn shares(app: &Hani, owner: Owner) -> (Profile, f32) {
    let own = app.own(owner);
    (owner.profile(own), own.strength)
}

/// Every tool that has been in hand is as it was in `before`.
fn as_they_were(before: &[(Owner, Own)], app: &Hani) -> TestCaseResult {
    for (owner, was) in before {
        prop_assert!(Owner::every().any(|named| named == *owner), "{owner:?} has no name");
        prop_assert_eq!(app.own(*owner).radius, was.radius, "{:?}", owner);
        if owner.has_shares() {
            prop_assert_eq!(
                shares(app, *owner),
                (owner.profile(*was), was.strength),
                "{:?}",
                owner
            );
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
    update(&mut app, Message::BrushRadiusChanged(radius));
    // A share of the way its slider goes, which is all a control can send.
    let spec = app.strength_spec();
    let strength = spec.least() + share * (spec.most() - spec.least());
    update(&mut app, Message::BrushStrengthChanged(strength));
    update(
        &mut app,
        match FalloffCurve::ALL.get(shape) {
            Some(curve) => Message::FalloffChanged(*curve),
            None => Message::Studio(StudioMessage::RoundChosen),
        },
    );
    update(&mut app, Message::Studio(StudioMessage::PlateauChanged(plateau)));
    app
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
    update(&mut app, Message::BrushRadiusChanged(9.0));
    update(&mut app, Message::BrushStrengthChanged(0.77));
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
    /// still.
    #[test]
    fn any_numbers_on_any_tools_are_there_in_the_next_run(
        sets in proptest::collection::vec(
            (any::<proptest::sample::Index>(), 0.0f32..40.0, 0.0f32..=1.0, 0usize..8, 0.0f32..=1.0),
            1..6,
        ),
    ) {
        let rows = every_row();
        let mut app = started(Places::of_its_own("588-any"));
        for (row, radius, strength, shape, plateau) in sets {
            app = set(app, *row.get(&rows), (radius, strength, shape, plateau));
        }
        let before = app.every_own();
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
            update(&mut app, Message::BrushRadiusChanged(size));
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
    update(app, Message::OpenChosen(Some(path.to_path_buf())));
    assert_ne!(app.documents, documents, "not opened: {}", app.status);
}

const TOOLS: [BrushKind; 3] = [BrushKind::Clay, BrushKind::Smooth, BrushKind::Draw];

/// Three brushes each given numbers, `by` larger than those of 0.
fn work(app: &mut Hani, by: f32) {
    for (at, kind) in TOOLS.into_iter().enumerate() {
        brush(app, kind);
        update(app, Message::BrushRadiusChanged(1.0 + at as f32 + by));
        update(app, Message::BrushStrengthChanged(0.2 + 0.1 * at as f32));
        update(app, Message::FalloffChanged([FalloffCurve::Sharp, FalloffCurve::Linear][at % 2]));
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
    update(app, Message::ImportLoaded(ImportPayload::new(Ok(read))));
}

/// A crash net of the sculpt in `of` recovered. The net goes with it.
fn recover(app: &mut Hani, of: PathBuf) {
    app.unsaved = false;
    let net = of.with_file_name("net.hani");
    std::fs::copy(&of, &net).expect("a net to recover");
    app.net = Net::offering(net);
    update(app, Message::RecoverAutosave);
}

/// The sizes set on a sculpt, and what is done in the next run: opened again
/// by any road, that sculpt has them, whatever was set on the starting ball
/// before it; any other starts them afresh, at the one size in hand. The
/// falloff and the strength stay whatever comes.
#[test]
fn the_sizes_are_the_sculpts_they_were_set_on() {
    // What is done, and the size every tool then has, or the ones it was left
    // at.
    let cases: [(&str, Does, Option<f32>); 12] = [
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
        ("recovered", |app, kept| recover(app, kept.second()), None),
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
                update(app, Message::NewSculpt);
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

/// A sculpt never saved: its sizes are there at the next start, on the ball
/// and on what is recovered of it, and on no file; and saved under a name,
/// they are that file's.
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
        ("recovered", |app, kept| recover(app, kept.first()), LEFT),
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
                update(app, Message::BrushStrengthChanged(0.33));
            },
            LEFT,
        ),
        (
            "a size",
            |app, _| {
                brush(app, BrushKind::Clay);
                update(app, Message::BrushRadiusChanged(8.0));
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
        open(&mut app, &kept.first());
        assert_eq!(sizes(&mut app, case), expected, "{case}");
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
    update(&mut app, Message::BrushRadiusChanged(1.5));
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

/// A tool whose size went with its sculpt has its falloff and its strength in
/// the next run, and starts at the size in hand as it is taken up there.
#[test]
fn a_tool_whose_size_is_gone_starts_at_the_size_in_hand_a_run_later() {
    let mut app = started(Places::of_its_own("588-gone"));
    work(&mut app, 0.0);
    app.unsaved = false;
    update(&mut app, Message::NewSculpt);
    let mut app = again(app);
    update(&mut app, Message::BrushRadiusChanged(7.0));
    assert_eq!(sizes(&mut app, "a run later"), [7.0; 3]);
}

/// The size a tool was left at on a sculpt, there again as it is opened, is
/// set by no hand: the kept brush in hand is not changed by it, as it is not
/// by the size of a file's view.
#[test]
fn a_size_that_comes_back_with_its_sculpt_is_no_change_of_the_brush() {
    let kept = Sculpts::new("588-no-change");
    let mut app = started(Places::of_its_own("588-no-hand"));
    brush(&mut app, BrushKind::Clay);
    update(&mut app, Message::BrushRadiusChanged(5.0));
    for message in [
        KeepMessage::SaveAsOpened,
        KeepMessage::SaveAsNamed("My clay".to_string()),
        KeepMessage::SaveAsKept,
    ] {
        update(&mut app, Message::Keep(message));
    }
    open(&mut app, &kept.first());
    update(&mut app, Message::BrushRadiusChanged(1.0));
    let mut app = again(app);
    let palette = app.studio.presets.palette();
    let at = palette.iter().position(|(brush, _)| brush.name == "My clay").expect("the brush");
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(at)));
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
    update(&mut app, Message::DynamicRadiusToggled(true));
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
        "brush.draw = hello",
        "brush.clay = falloff:Sharp plateau:9 strength:77",
        "brush.smooth = falloff:Wide plateau:0.5 strength:NaN",
        "brush.pinch = falloff:Finch plateau:0.5 strength:0.5",
        "mask = strength:-3 plateau:0.25 falloff:Round",
        "brush.twist = falloff:Sharp plateau:0 strength:1",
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
    let untouched = [BrushKind::Draw, BrushKind::Smooth, BrushKind::Pinch, BrushKind::Inflate];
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

    update(&mut app, Message::BrushRadiusChanged(1.5));
    let text = written(&app);
    for kept in ["brush.twist:3", "brush.twist = falloff:Sharp plateau:0 strength:1", "finch = 3"] {
        assert!(text.contains(kept), "{kept} is gone:\n{text}");
    }
    assert!(text.contains("brush.clay:1.5"), "{text}");
    // And with the sculpt back in place, the sizes of it go on being all.
    recover(&mut app, Sculpts::new("588-of-nonsense").first());
    update(&mut app, Message::BrushRadiusChanged(1.25));
    let text = written(&app);
    assert!(text.contains("brush.clay:1.25") && text.contains("brush.twist:3"), "{text}");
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
    Message::FieldSet(
        key.into(),
        Box::new(step),
        Release::Owed(Box::new(Message::ToolNumberReleased)),
    )
}

/// The file is written once a slider, a drag of S or a value entered is done,
/// and not at a step of one, nor for a press on the canvas; what a bracket
/// key held left is there after the next thing done.
#[test]
fn the_file_is_written_when_a_change_is_finished() {
    let mut app = started(Places::of_its_own("588-when"));
    brush(&mut app, BrushKind::Clay);
    let mut last = written(&app);
    for (key, moves) in [
        (RADIUS_KEY, [Message::BrushRadiusChanged(2.0), Message::BrushRadiusChanged(2.5)]),
        (STRENGTH_KEY, [Message::BrushStrengthChanged(0.3), Message::BrushStrengthChanged(0.35)]),
    ] {
        for moved in moves {
            update(&mut app, step(key, moved));
            update(&mut app, Message::Frame);
            assert_eq!(written(&app), last, "{key}: a step wrote");
        }
        update(&mut app, Message::FieldReleased(key.into()));
        let now = written(&app);
        assert_ne!(now, last, "{key} let go was not written");
        last = now;
    }
    // A stroke pays what a wheel over a slider owes, and waits for no disk.
    update(&mut app, step(RADIUS_KEY, Message::BrushRadiusChanged(3.0)));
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

    // And with nothing done after them, by a close.
    brush(&mut app, BrushKind::Clay);
    key_down(&mut app, "[");
    assert_ne!(size(&app), app.brush.radius);
    drop(app.flush_settings());
    assert_eq!(size(&app), app.brush.radius, "at a close");
}

/// The size, the strength and the flat middle, wherever they are drawn, owe a
/// release: without it a step is written as it is made.
#[test]
fn each_slider_of_a_tools_numbers_owes_a_release() {
    let mut app = started(Places::of_its_own("588-owes"));
    app.expanded = [true; crate::message::PanelSection::ALL.len()];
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
    update(&mut one, Message::BrushStrengthChanged(0.71));
    brush(&mut two, BrushKind::Smooth);
    update(&mut two, Message::BrushStrengthChanged(0.61));
    update(&mut one, Message::CloseRequested(iced::window::Id::unique()));
    update(&mut two, Message::CloseRequested(iced::window::Id::unique()));
    let app = started(two.places.clone());
    let strength = |kind| app.own(Owner::Brush(kind)).strength;
    assert_eq!((strength(BrushKind::Clay), strength(BrushKind::Smooth)), (0.71, 0.61));
}

/// An application that read none of the last run's numbers, which a replay's
/// is, writes none of its own.
#[test]
fn an_application_that_read_none_writes_none() {
    let mut app = app_of_its_own();
    work(&mut app, 0.0);
    update(&mut app, Message::CloseRequested(iced::window::Id::unique()));
    assert_eq!(written(&app), "");
}

/// A kept brush whose size, cross-section and strength are its own: put by
/// under the mask at a close, it is what it was when it is taken up in the
/// next run, and is not said to be changed. Left in hand changed, its numbers
/// are its family's own tool's, which is shown as it is.
#[test]
fn a_kept_brush_is_itself_in_the_next_run() {
    let mut app = started(Places::of_its_own("588-kept-brush"));
    brush(&mut app, BrushKind::Clay);
    update(&mut app, Message::BrushRadiusChanged(2.5));
    update(&mut app, Message::BrushStrengthChanged(0.42));
    update(&mut app, Message::Studio(StudioMessage::RoundChosen));
    for message in [
        KeepMessage::SaveAsOpened,
        KeepMessage::SaveAsNamed("My clay".to_string()),
        KeepMessage::SaveAsKept,
    ] {
        update(&mut app, Message::Keep(message));
    }
    update(&mut app, Message::RailChosen(Rail::Mask));
    update(&mut app, Message::BrushStrengthChanged(0.9));
    update(&mut app, Message::FalloffChanged(FalloffCurve::Wide));
    let mut app = again(app);
    let clay = (Profile { shape: Shape::Round, plateau: 0.0 }, 0.42);
    assert_eq!(app.own(Owner::Brush(BrushKind::Clay)).radius, 2.5);
    assert_eq!(shares(&app, Owner::Brush(BrushKind::Clay)), clay);
    // Its family's own button takes Clay up; the palette, the kept brush.
    brush(&mut app, BrushKind::Clay);
    update(&mut app, Message::BrushStrengthChanged(0.11));
    let palette = app.studio.presets.palette();
    let at = palette.iter().position(|(brush, _)| brush.name == "My clay").expect("the brush");
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(at)));
    let taken = app.taken_up().expect("a kept brush");
    assert_eq!((taken.preset.name.as_str(), taken.changed), ("My clay", false));
    assert_eq!((app.brush.radius, app.brush.strength), (2.5, 0.42));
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
    update(&mut app, Message::BrushRadiusChanged(2.5));
    update(&mut app, Message::BrushStrengthChanged(0.13));
    let mut app = again(app);
    assert_eq!(in_hand(&app), (2.5, 0.13, false));
    // And kept at another, it says both.
    update(&mut app, Message::BrushRadiusChanged(1.5));
    update(&mut app, Message::BrushStrengthChanged(0.33));
    update(&mut app, Message::Keep(KeepMessage::Save));
    let mut app = again(app);
    assert_eq!(in_hand(&app), (1.5, 0.33, false));
    update(&mut app, Message::BrushRadiusChanged(3.5));
    update(&mut app, Message::BrushStrengthChanged(0.23));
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
