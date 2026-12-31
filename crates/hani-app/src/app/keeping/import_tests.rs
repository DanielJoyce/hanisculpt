// SPDX-License-Identifier: AGPL-3.0-only

//! A brush taken in from a file is never kept over one there is. Issue 817.

use std::collections::BTreeMap;
use std::path::PathBuf;

use proptest::prelude::*;

use super::super::presets::{MAX_PRESETS, Preset, Presets, lines_of};
use super::super::test_support::{app_of_its_own, app_over};
use super::*;

/// *Import*, of files of this text, and what the status line says.
fn import(app: &mut Hani, files: &[&str]) -> String {
    let headed = |text: &&str| Ok(("a.brush".to_string(), format!("format = 1\n{text}")));
    let read = files.iter().map(headed).collect();
    drop(app.update(Message::Studio(StudioMessage::BrushImported(Some(read)))));
    app.status.to_string()
}

/// Every file of the brushes' directory, and what is in it.
fn files(app: &Hani) -> BTreeMap<PathBuf, String> {
    let directory = app.places.data_file("brushes").expect("a data directory");
    let Ok(read) = std::fs::read_dir(directory) else {
        return BTreeMap::new();
    };
    read.map(|entry| entry.expect("an entry").path())
        .map(|path| (path.clone(), std::fs::read_to_string(path).expect("a brush file")))
        .collect()
}

fn names(app: &Hani) -> Vec<&str> {
    app.studio.presets.list.iter().map(|preset| preset.name.as_str()).collect()
}

/// The ticket's own: a brush of one's own is still there, unchanged, on the
/// palette and the disk, after a file with another of its name, in capitals
/// or not; and one that came with the application is still the one that
/// came.
#[test]
fn a_brush_of_your_own_is_not_written_over_by_an_import() {
    let mut app = app_of_its_own();
    assert_eq!(import(&mut app, &["Gouge = push:-1, size:2\n"]), "imported 1: Gouge");
    let (mine, disk) = (app.studio.presets.list[0].clone(), files(&app));
    let said = import(&mut app, &["Gouge = push:-0.5\nGOUGE = push:-0.25\n", "clay = lazy:9\n"]);
    assert_eq!(said, "imported 3: Gouge 2, GOUGE 3, clay 2; 3 renamed");
    assert!(app.studio.presets.list.contains(&mine));
    let after = files(&app);
    assert!(disk.iter().all(|(path, text)| after.get(path) == Some(text)), "{after:#?}");
    assert_eq!(after.len(), 4);
    let palette = app.studio.presets.palette();
    let clay = palette.iter().find(|(preset, _)| preset.name == "Clay").expect("Clay");
    assert_eq!(clay.1, Place::Core);
    drop(palette);
    assert_eq!(Presets::load(&app.places), app.studio.presets);
}

/// A pack taken in twice, two brushes of one name inside it and one that
/// was given a number: nothing comes the second time.
#[test]
fn a_pack_taken_in_again_brings_nothing() {
    let pack = "Gouge = push:-1\nGouge = push:-0.5\nClay = lazy:9\nClay 2 = lazy:20\nStep = \n";
    let mut app = app_of_its_own();
    assert_eq!(
        import(&mut app, &[pack]),
        "imported 5: Gouge, Gouge 2, Clay 2, Clay 3, Step; 3 renamed"
    );
    let (presets, disk) = (app.studio.presets.clone(), files(&app));
    assert_eq!(import(&mut app, &[pack]), "no brush imported; 5 already here");
    assert_eq!((&app.studio.presets, files(&app)), (&presets, disk));
    // One brought up to date comes beside the old.
    let newer = pack.replace("Step = ", "Step = lazy:5");
    assert_eq!(import(&mut app, &[&newer]), "imported 1: Step 2; 1 renamed; 4 already here");
    // With a file that holds none said after it.
    assert_eq!(
        import(&mut app, &[pack, ""]),
        "no brush imported; 5 already here; but a.brush holds no brush"
    );
}

/// With no room for all, those there is no room for are not counted, and
/// none is written that is not on the palette.
#[test]
fn an_import_with_no_room_for_all_keeps_what_fits() {
    let mut app = app_of_its_own();
    let many: String = (0..MAX_PRESETS + 5).map(|at| format!("p{at} = lazy:{at}\n")).collect();
    let said = import(&mut app, &[&many]);
    assert!(said.starts_with(&format!("imported {MAX_PRESETS}: p0, ")), "{said}");
    assert!(said.ends_with(&format!("; but no room for p{MAX_PRESETS}")), "{said}");
    assert_eq!(import(&mut app, &["p0 = size:3\n"]), "no brush imported: no room for p0 2");
    assert_eq!(files(&app).len(), MAX_PRESETS);
}

/// A brush a second copy of the application has kept, on the disk and not
/// on this palette, is not written over; the same brush read from a file
/// comes onto the palette.
#[test]
fn a_brush_only_on_the_disk_is_not_written_over_by_an_import() {
    let mut here = app_of_its_own();
    let mut there = app_over(here.places.clone());
    import(&mut there, &["Gouge = push:-1\nStep = lazy:3\n"]);
    let disk = files(&here);
    let said = import(&mut here, &["gouge = push:-0.5\nstep = lazy:3\n"]);
    assert_eq!(said, "imported 2: gouge 2, Step; 1 renamed");
    assert_eq!(names(&here), ["gouge 2", "Step"]);
    let after = files(&here);
    assert!(disk.iter().all(|(path, text)| after.get(path) == Some(text)));
    assert_eq!(after.len(), 3);
}

/// A brush that could not be written is on the palette, and the status line
/// says that it is not on the disk.
#[test]
fn an_import_that_cannot_be_written_says_so() {
    let mut app = app_of_its_own();
    let directory = app.places.data_file("brushes").expect("a data directory");
    std::fs::create_dir_all(&directory).unwrap();
    let _blocked = crate::files::InTheWay::of(&directory.join("gouge.brush"));
    let said = import(&mut app, &["Gouge = push:-1\n"]);
    let kept = "imported 1: Gouge; but Gouge not kept: ";
    assert!(said.starts_with(kept), "{said}");
}

fn line() -> impl Strategy<Value = String> {
    let name = prop::sample::select(vec!["Clay", "clay", "Clay 2", "Mine", "MINE", "Mine 3"]);
    (name, 0..4u32).prop_map(|(name, lazy)| format!("{name} = brush:Clay, lazy:{}\n", lazy * 5))
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// Whatever packs come one after another: every brush there was is
    /// there still, on the palette and the disk, every brush of the pack is
    /// one of the palette's, no two have one name, and the last pack again
    /// brings nothing.
    #[test]
    fn an_import_loses_no_brush(
        packs in prop::collection::vec(prop::collection::vec(line(), 1..5), 1..5)
    ) {
        let mut app = app_of_its_own();
        for pack in &packs {
            let pack = pack.concat();
            let before = app.studio.presets.list.clone();
            import(&mut app, &[&pack]);
            let list = app.studio.presets.list.clone();
            prop_assert!(before.iter().all(|held| list.contains(held)));
            prop_assert_eq!(&Presets::load(&app.places), &app.studio.presets);
            let palette = app.studio.presets.palette();
            for brush in lines_of(&pack) {
                let is = |(held, _): &(&Preset, Place)| held.key() == brush.key();
                prop_assert!(palette.iter().any(is), "{} is lost", brush.name);
            }
            let mut held: Vec<String> =
                palette.iter().map(|(preset, _)| preset.name.to_uppercase()).collect();
            let all = held.len();
            held.sort();
            held.dedup();
            prop_assert_eq!(held.len(), all);
            drop(palette);
            let said = import(&mut app, &[&pack]);
            prop_assert!(said.starts_with("no brush imported; "), "{}", said);
            prop_assert_eq!(&app.studio.presets.list, &list);
        }
    }
}
