// SPDX-License-Identifier: AGPL-3.0-only

//! What is kept to be asked for again, over the whole application (issue
//! 460). See `app/cache.rs`.

use hani_core::testing::Scratch;
use iced::widget::image::Handle;
use proptest::prelude::*;

use super::adding::{Insert, Kind, Setup};
use super::at_pointer::OpenMenu;
use super::cache::Cache;
use super::cache::bounds::Bounds;
use super::insert_brushes::ModelPictures;
use super::maps::{self, MapName, MapOf};
use super::models::{self, Fineness, MOST_MODELS, Model};
use super::paint_preview::PaintPictures;
use super::pictures::Pictures;
use super::presets::{self, Preset, StampOf};
use super::pressing::{self, Screen};
use super::read_room::{ROOMY, let_what_is_kept_go};
use super::status::Status;
use super::swatch::{MOST_TILES, Tiles};
use super::test_support::{app, app_of_its_own, press, release, update};
use super::{Hani, Message, brush_pictures, library};
use crate::app::{AddMessage, LoadedStamp, StudioMessage, Workspace, WorkspaceMessage};
use crate::message::PointerEvent;

/// A map's file whose shape leans about `lean` half-widths past its square:
/// `which` tells one from another.
pub(super) fn a_leaning_map(which: usize, lean: f32) -> Vec<u8> {
    let apart = which as f32 * 0.01;
    maps::tests::exr_of(65, 65, move |x, y| {
        let (u, v) = (x as f32 / 32.0 - 1.0, y as f32 / 32.0 - 1.0);
        let dome = (1.0 - (u * u + v * v) / 0.6).max(0.0);
        let out = (lean + 1.0) * dome;
        (out - apart * dome, out, dome)
    })
}

/// A brush picture's file, `across` pixels a side: `which` tells one from
/// another.
pub(super) fn a_picture_file(which: usize, across: u32) -> Vec<u8> {
    let picture = image::ImageBuffer::from_fn(across, across, |x, y| {
        image::Luma([((x * 97 + y * 31 + which as u32 * 7) % 65_536) as u16])
    });
    let mut bytes = Vec::new();
    image::DynamicImage::ImageLuma16(picture)
        .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
        .expect("a png writes");
    bytes
}

/// A rack of `count` paints, each of its own colour, in hand.
fn a_rack_of(app: &mut Hani, count: u32) {
    let mut text = String::from("name = Many\n");
    for paint in 0..count {
        text.push_str(&format!("paint = paint\t{:06X}\t\tNumber {paint}\n", paint * 80_021));
    }
    app.painting.rack.racks.push(super::rack::Rack::from_text(&text).expect("a rack"));
    app.painting.rack.in_hand = app.painting.rack.racks.len() - 1;
}

/// Everything there is a picture of is in the panel at every view, scrolled to
/// or not. So with more in a panel than a cache is to keep, each is made once
/// and not once a view; and what the panel showed is let go once another is up.
#[test]
fn a_panel_of_more_than_the_bound_makes_its_pictures_once() {
    let mut app = app();
    app.page = None;
    app.pictures = Pictures {
        tiles: Tiles(Cache::of_count(3)),
        models: ModelPictures(Cache::of_count(3)),
        paints: PaintPictures::of_bytes(3 * 44 * 44 * 4),
    };
    let made = |app: &Hani| {
        let of = &app.pictures;
        (of.tiles.0.made(), of.models.0.made(), of.paints.kept_and_made().1)
    };
    a_rack_of(&mut app, 40);
    // The insert brush of the simple shapes: five models.
    let palette = app.studio.presets.palette();
    let shapes = palette.iter().position(|(preset, _)| preset.models.len() > 3);
    let shapes = shapes.expect("an insert brush of its own");
    for (workspace, least) in [(Workspace::Sculpt, (30, 5, 0)), (Workspace::Paint, (30, 5, 40))] {
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(workspace)));
        if workspace == Workspace::Sculpt {
            update(&mut app, Message::Studio(StudioMessage::PresetChosen(shapes)));
            app.menu = Some(OpenMenu::Palette(glam::Vec2::new(300.0, 200.0)));
        }
        drop(app.view());
        let first = made(&app);
        assert!(
            first.0 >= least.0 && first.1 >= least.1 && first.2 >= least.2,
            "{workspace:?} does not show more than the bound: {first:?}"
        );
        for _ in 0..4 {
            drop(app.view());
        }
        assert_eq!(made(&app), first, "{workspace:?} makes its pictures again at every view");
    }
    assert_eq!(app.pictures.tiles.0.len(), 3, "the palette is gone and its pictures are not");
    assert!(app.pictures.models.0.len() <= 3);
}

/// The bounds hold all that a panel may show, so what is looked at by turns is
/// not made again each time either.
#[test]
fn the_bounds_hold_the_widest_panel() {
    let app = app();
    let palette = presets::core().len() + presets::MAX_PRESETS;
    assert!(palette <= MOST_TILES, "a palette of {palette}");
    assert!(MOST_MODELS <= app.pictures.models.0.most());
    assert_eq!(app.pictures.tiles.0.most(), MOST_TILES);
}

/// A map taken in, under a name of its own.
fn taken_in(which: usize, lean: f32) -> MapName {
    maps::take_in(&format!("leans {which}.exr"), &a_leaning_map(which, lean)).expect("a map")
}

/// A brush that sets `map` down.
fn a_brush_of(map: MapOf) -> Preset {
    let mut preset = Preset::plain(map.label());
    preset.add = Some(Setup::plain(Kind::Map(map)));
    preset
}

/// However many maps are shown, what is kept of their shapes is within its
/// bound; and two that are each over half of it, looked at by turns, have their
/// tiles drawn once.
#[test]
fn maps_by_turns_are_kept_within_their_bound() {
    let mut app = app();
    let brushes = [0, 1, 2].map(|which| a_brush_of(MapOf::Named(taken_in(which, 5.0))));
    let (most, weight, _) = maps::most_weight_and_made();
    let one = maps::relief(MapOf::named("leans 2").expect("kept")).expect("a shape");
    assert!(one.most_bytes() * 2 > most, "two of them fit: {} of {most}", one.most_bytes());
    assert!(weight <= most, "{weight} is kept of {most}");
    app.studio.presets.list.extend(brushes.clone());
    drop(app.view());
    let shown = brushes.each_ref().map(|brush| app.tile_picture(brush).handle.id());
    let (_, weight, made) = maps::most_weight_and_made();
    assert!(weight <= most, "{weight} is kept of {most}");
    for _ in 0..3 {
        drop(app.view());
        let again = brushes.each_ref().map(|brush| app.tile_picture(brush).handle.id());
        assert_eq!(again, shown, "a tile was drawn again");
    }
    assert_eq!(maps::most_weight_and_made().2, made, "a shape was made again for a view");
}

/// The map in hand is held by what has it in hand: let go of those kept, for
/// others or for the memory, it is not made again at each step of a drag.
#[test]
fn the_map_in_hand_is_not_made_again_while_it_is_dragged() {
    let mut app = app();
    let in_hand = MapOf::Named(taken_in(0, 0.2));
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Map(in_hand)))));
    maps::let_go();
    let before = maps::most_weight_and_made().2;
    let at = super::test_support::centre_of_viewport();
    press(&mut app, at);
    for step in 1..6 {
        let to = at + iced::Vector::new(step as f32 * 20.0, 0.0);
        drag_to(&mut app, to);
        maps::let_go();
    }
    release(&mut app);
    assert!(app.unsaved, "the map was not set down: {}", app.status);
    assert_eq!(maps::most_weight_and_made().2, before, "made again in the drag");
}

fn drag_to(app: &mut Hani, to: iced::Vector) {
    let moved = PointerEvent::Moved { position: to, size: super::test_support::SIZE };
    update(app, Message::Pointer(moved));
    // As if a frame followed: a move waits for one.
    app.handle_moves();
}

/// The brushes read again, a name may find another file: what was kept of the
/// one it found before is not shown for it, nor set down.
#[test]
fn what_a_name_found_before_is_let_go_when_the_brushes_are_read_again() {
    let mut app = app_of_its_own();
    let name = taken_in(0, 0.2);
    let brush = a_brush_of(MapOf::Named(name));
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Map(MapOf::Named(name))))));
    let shape = app.inserts.shape_of(MapOf::Named(name)).expect("a shape");
    let tile = app.tile_picture(&brush).handle.id();
    assert_eq!(app.tile_picture(&brush).handle.id(), tile);

    let another = maps::take_in("leans 0.exr", &a_leaning_map(40, 0.2)).expect("a map");
    assert_eq!(another, name);
    update(&mut app, Message::Studio(StudioMessage::BrushesReloaded));
    let after = app.inserts.shape_of(MapOf::Named(name)).expect("a shape");
    assert!(!std::sync::Arc::ptr_eq(&shape, &after), "the shape in hand is the old file's");
    assert_ne!(app.tile_picture(&brush).handle.id(), tile, "the tile is of the old file");
}

/// What is let go for the memory is what comes free: of a map the sizes that
/// were built, and of what the hand has nothing.
#[test]
fn what_is_let_go_is_counted_as_it_comes_free() {
    let (one, other) = (MapOf::Named(taken_in(0, 0.2)), MapOf::Named(taken_in(1, 0.2)));
    let in_hand = maps::relief(other).expect("a shape");
    let shape = maps::relief(one).expect("a shape").held_bytes();
    assert!(shape < in_hand.most_bytes() / 2, "it was built whole");
    let picture = brush_pictures::take_in("scratches.png", &a_picture_file(0, 64));
    let picture = picture.map(|(_, read)| read.size() * read.size() * 4).expect("a picture");
    let gear = models::tests::gear_obj(9, 9.0, 12.0, 4.0);
    let gear = models::keep("Gear let go", gear.as_bytes(), "obj").expect("kept");
    let ready = models::ready(gear, Fineness::Preview, ROOMY).expect("ready");
    assert_eq!(let_what_is_kept_go(), (shape + picture) as u64);
    let model = ready.volume.stats().resident_bytes as u64;
    drop(ready);
    assert_eq!(let_what_is_kept_go(), 0, "it was all let go");
    models::ready(gear, Fineness::Preview, ROOMY).expect("ready");
    assert_eq!(let_what_is_kept_go(), model);
}

/// In a browser the three bounds are a tenth of the page, and one ordinary
/// large model with its drag, or one large map, is kept there still.
#[test]
fn a_browser_keeps_less_and_one_large_thing_still_fits() {
    let (desktop, browser) = (Bounds::of(false), Bounds::of(true));
    assert_eq!(super::cache::bounds::HERE, desktop);
    let all = |bounds: Bounds| (bounds.models + bounds.shapes + bounds.pictures) as u64;
    assert!(all(browser) <= (4 << 30) / 10, "{} of a page", all(browser));
    let large = maps::relief(MapOf::Named(taken_in(0, 3.0))).expect("a shape").most_bytes();
    for bounds in [desktop, browser] {
        // `docs/LIBRARY.md`: a figure of 130 MB, and a mesh's 114 and 19.
        assert!(bounds.models >= 133_000_000 && bounds.shapes >= large, "{bounds:?}, {large}");
    }
}

/// However many brush pictures are shown, what is kept of them is within its
/// bound.
#[test]
fn brush_pictures_are_kept_within_their_bound() {
    let small = a_picture_file(0, 512);
    let (_, first) = brush_pictures::take_in("picture 0.png", &small).expect("a picture");
    let bytes = first.size() * first.size() * size_of::<f32>();
    let (most, weight, _) = brush_pictures::most_weight_and_made();
    assert_eq!(weight, bytes);
    let past = most / bytes + 2;
    for which in 1..past {
        let file = a_picture_file(which, 512);
        brush_pictures::take_in(&format!("picture {which}.png"), &file).expect("a picture");
    }
    let (_, weight, made) = brush_pictures::most_weight_and_made();
    assert_eq!((weight, made), (most / bytes * bytes, past));
    // One let go is read again when it is wanted.
    let name = MapName::new("picture 0").expect("a name");
    let again = brush_pictures::alpha(name).expect("it is in the library still");
    assert!(!std::sync::Arc::ptr_eq(&first, &again));
    assert_eq!(brush_pictures::most_weight_and_made().2, past + 1);
}

/// A brush that stamps the user's own picture `name`.
fn a_brush_of_picture(name: MapName) -> Preset {
    let mut preset = Preset::plain(name.as_str());
    preset.stamp = Some((StampOf::Own(name), 0.5));
    preset
}

/// The application at the palette, its library in files of a scratch folder.
fn at_the_palette_of_files(called: &str) -> (Scratch, Hani) {
    let scratch = Scratch::new(called);
    *library::library() = library::Library::open(scratch.join("library"));
    let mut app = app_of_its_own();
    app.page = None;
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    app.menu = Some(OpenMenu::Palette(glam::Vec2::new(300.0, 200.0)));
    (scratch, app)
}

/// A picture or a map changed on the disk by another program: the palette is
/// drawn at once, and again without it once its file is hashed, whatever its
/// length. Taken in hand it is refused, before it was hashed or after; and
/// taken in again its brush has its picture again.
#[test]
fn a_changed_file_leaves_the_palette_and_comes_back_taken_in_again() {
    let (scratch, mut app) = at_the_palette_of_files("changed-in-the-palette");
    // The map's file is over 1 MiB, the picture's a few kilobytes.
    let map_file = |which| a_wide_map(which, 577);
    assert!(map_file(0).len() > 1 << 20, "{}", map_file(0).len());
    let picture = [a_picture_file(3, 64), a_picture_file(4, 64)];
    let map = [map_file(0), map_file(9)];
    let taken_in = |app: &mut Hani, is_map: bool| {
        if is_map {
            maps::take_in("changed map.exr", &map[0]).expect("a map")
        } else {
            let (name, alpha) = brush_pictures::take_in("changed.png", &picture[0]).expect("one");
            let loaded = LoadedStamp { name: name.as_str().into(), alpha, own: Some(name) };
            let loaded = StudioMessage::StampImageLoaded(Some(Ok(loaded)));
            update(app, Message::Studio(loaded));
            name
        }
    };
    for (is_map, files, extension) in [(false, &picture, "png"), (true, &map, "exr")] {
        let name = taken_in(&mut app, is_map);
        let (brush, choose) = if is_map {
            let of = MapOf::Named(name);
            (a_brush_of(of), Message::Add(AddMessage::Chosen(Some(Insert::Map(of)))))
        } else {
            (a_brush_of_picture(name), Message::Studio(StudioMessage::OwnPictureChosen(name)))
        };
        app.studio.presets.list.push(brush.clone());
        let tile = |app: &Hani| app.tile_picture(&brush).handle;
        let right = tile(&app);
        library::library().wait_until_hashed();
        assert_eq!(tile(&app).id(), right.id(), "what was right is drawn again");

        let hash = crate::sha256::Hash::of(&files[0]);
        let file = format!("library/items/{}.{extension}", hash.hex());
        std::fs::write(scratch.join(&file), &files[1]).expect("changed");
        read_anew(&app);
        drop(app.view());
        library::library().wait_until_hashed();
        let without = tile(&app);
        assert!(pixels_of(&without) != pixels_of(&right), "{file}: the changed file's");
        drop(app.view());
        assert_eq!(tile(&app).id(), without.id(), "{file}: drawn again at every view");
        update(&mut app, choose.clone());
        assert!(app.status.contains("changed on the disk"), "{file}: {}", app.status);

        assert_eq!(taken_in(&mut app, is_map), name);
        assert!(pixels_of(&tile(&app)) == pixels_of(&right), "{file}: added again");
        app.status = Status::default();
        update(&mut app, choose.clone());
        assert!(!app.status.contains("changed on the disk"), "{file}: {}", app.status);

        // Put away, and shown again but not hashed when it is chosen.
        update(&mut app, Message::Add(AddMessage::Chosen(None)));
        std::fs::write(scratch.join(&file), &files[1]).expect("changed");
        library::library().hash_nothing_beside();
        read_anew(&app);
        drop(app.view());
        update(&mut app, choose);
        assert!(app.status.contains("changed on the disk"), "{file}: {}", app.status);
        assert!(pixels_of(&tile(&app)) == pixels_of(&without), "{file}: refused in hand");

        // Another file under its name is another picture.
        let other = if is_map {
            maps::take_in("changed map.exr", &files[1]).expect("a map")
        } else {
            brush_pictures::take_in("changed.png", &files[1]).expect("a picture").0
        };
        assert_eq!(other, name);
        let other = pixels_of(&tile(&app));
        assert!(other != pixels_of(&right) && other != pixels_of(&without), "{file}: another");
        library::read_again();
    }
}

/// Everything read of the library's files and drawn of them is made again.
fn read_anew(app: &Hani) {
    brush_pictures::forget_kept();
    maps::forget_kept();
    app.pictures.forget_the_library();
}

/// Write the file at `path`, `at` so many seconds: two writings are told apart
/// however near they were.
fn written(path: &std::path::Path, bytes: &[u8], at: u64) {
    std::fs::write(path, bytes).expect("written");
    let file = std::fs::File::options().write(true).open(path).expect("opened");
    let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(at);
    file.set_modified(at).expect("a time");
}

/// A tile drawn of a changed file that was not hashed yet does not outlast the
/// file: added again, or put back by the other program and then chosen or found
/// right beside the window, its brush has its own picture again.
#[test]
fn a_tile_of_a_changed_file_goes_when_the_item_is_put_right() {
    #[derive(Debug, Clone, Copy)]
    enum PutRight {
        AddedAgain,
        BackAndChosen,
        BackAndHashed,
    }
    use PutRight::{AddedAgain, BackAndChosen, BackAndHashed};
    let (scratch, mut app) = at_the_palette_of_files("put-right");
    library::library().hash_nothing_beside();
    let ways = [AddedAgain, BackAndChosen, BackAndHashed];
    let each = [false, true].into_iter().flat_map(|is_map| ways.map(|way| (is_map, way)));
    for (which, (is_map, way)) in each.enumerate() {
        let [was, now] = [which, which + 9]
            .map(|which| if is_map { a_wide_map(which, 65) } else { a_picture_file(which, 64) });
        let take_in = || {
            if is_map {
                maps::take_in(&format!("right {which}.exr"), &was).expect("a map")
            } else {
                brush_pictures::take_in(&format!("right {which}.png"), &was).expect("one").0
            }
        };
        let name = take_in();
        let (brush, choose) = if is_map {
            let of = MapOf::Named(name);
            (a_brush_of(of), Message::Add(AddMessage::Chosen(Some(Insert::Map(of)))))
        } else {
            (a_brush_of_picture(name), Message::Studio(StudioMessage::OwnPictureChosen(name)))
        };
        let tile = |app: &Hani| pixels_of(&app.tile_picture(&brush).handle);
        let right = tile(&app);
        let extension = if is_map { "exr" } else { "png" };
        let hash = crate::sha256::Hash::of(&was).hex();
        let path = scratch.join(format!("library/items/{hash}.{extension}"));

        written(&path, &now, 1);
        read_anew(&app);
        assert!(tile(&app) != right, "{way:?}, map {is_map}: the changed file's");
        match way {
            AddedAgain => assert_eq!(take_in(), name),
            BackAndChosen => {
                written(&path, &was, 2);
                app.status = Status::default();
                update(&mut app, choose);
                assert!(!app.status.contains("changed"), "{way:?}: {}", app.status);
            }
            BackAndHashed => {
                written(&path, &was, 2);
                library::library().hash_now();
            }
        }
        assert!(tile(&app) == right, "{way:?}, map {is_map}: put right");
    }
}

#[derive(Debug, Clone, Copy)]
enum Step {
    /// The file written by another program, as it was taken in or not.
    Written {
        right: bool,
    },
    /// One of two tiles of the item comes into sight.
    Viewed(usize),
    /// What waits is hashed.
    Hashed,
    Chosen,
    AddedAgain,
    /// The picture read is let go for room, and with it a tile or none.
    LetGo(Option<usize>),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        3 => any::<bool>().prop_map(|right| Step::Written { right }),
        4 => (0..2_usize).prop_map(Step::Viewed),
        2 => Just(Step::Hashed),
        1 => Just(Step::Chosen),
        1 => Just(Step::AddedAgain),
        2 => proptest::option::of(0..2_usize).prop_map(Step::LetGo),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

    /// Whatever another program does to an item's file and whenever it is
    /// hashed: what is taken in hand is the item, and once what was read is
    /// hashed, no tile is of anything else.
    #[test]
    fn a_changed_file_is_never_had_and_is_not_shown_for_long(
        steps in proptest::collection::vec(step(), 1..24),
    ) {
        let scratch = Scratch::new("in-any-order");
        *library::library() = library::Library::open(scratch.join("library"));
        library::library().hash_nothing_beside();
        brush_pictures::forget_kept();
        let [is, is_not] = [3, 4].map(|which| a_picture_file(which, 8));
        let (name, right) = brush_pictures::take_in("one.png", &is).expect("a picture");
        let hash = crate::sha256::Hash::of(&is).hex();
        let path = scratch.join(format!("library/items/{hash}.png"));
        // As `Tiles` keeps one: by what is to be shown, and what it was then.
        let mut tiles = [None, None];
        let view = |tile: &mut Option<_>| {
            let shown = library::library().to_show(library::Kind::Height, name);
            if tile.as_ref().is_none_or(|(was, _)| *was != shown) {
                *tile = Some((shown, brush_pictures::alpha(name).ok()));
            }
        };
        let mut file_is_right = true;
        for (at, step) in steps.into_iter().enumerate() {
            match step {
                Step::Written { right } => {
                    written(&path, if right { &is } else { &is_not }, at as u64);
                    file_is_right = right;
                }
                Step::Viewed(tile) => view(&mut tiles[tile]),
                Step::Hashed => library::library().hash_now(),
                Step::Chosen => match brush_pictures::found(name) {
                    Ok((_, had)) => prop_assert!(had == right, "another was taken in hand"),
                    Err(why) => prop_assert!(!file_is_right, "refused: {why}"),
                },
                Step::AddedAgain => {
                    brush_pictures::take_in("one.png", &is).expect("a picture");
                    file_is_right = true;
                }
                Step::LetGo(tile) => {
                    brush_pictures::forget_kept();
                    if let Some(tile) = tile {
                        tiles[tile] = None;
                    }
                }
            }
        }
        // Twice: what was overtaken is read again, and hashed again.
        for _ in 0..2 {
            tiles.iter_mut().for_each(view);
            library::library().hash_now();
        }
        tiles.iter_mut().for_each(view);
        for (_, shown) in tiles.into_iter().flatten() {
            prop_assert!(shown.is_none_or(|shown| shown == right), "a changed file is shown");
        }
    }
}

/// A changed file that a view has read is not what is had of the item once it is
/// taken in again, though it was not hashed yet.
#[test]
fn what_is_taken_in_again_is_of_the_file_it_was_taken_from() {
    let (scratch, _app) = at_the_palette_of_files("taken-in-again");
    let change = |was: &[u8], extension: &str, now: &[u8]| {
        let hash = crate::sha256::Hash::of(was).hex();
        std::fs::write(scratch.join(format!("library/items/{hash}.{extension}")), now).unwrap();
        brush_pictures::forget_kept();
        maps::forget_kept();
    };
    library::library().hash_nothing_beside();

    let [was, now] = [0, 9].map(|which| a_wide_map(which, 65));
    let map = MapOf::Named(maps::take_in("again map.exr", &was).expect("a map"));
    change(&was, "exr", &now);
    let changed = maps::relief(map).expect("read as it is");
    maps::take_in("again map.exr", &was).expect("a map");
    assert!(!std::sync::Arc::ptr_eq(&changed, &maps::relief(map).unwrap()), "the map");

    let [was, now] = [3, 4].map(|which| a_picture_file(which, 64));
    let (name, _) = brush_pictures::take_in("again.png", &was).expect("a picture");
    change(&was, "png", &now);
    let changed = brush_pictures::alpha(name).expect("read as it is");
    brush_pictures::take_in("again.png", &was).expect("a picture");
    assert!(!std::sync::Arc::ptr_eq(&changed, &brush_pictures::alpha(name).unwrap()), "picture");
}

fn pixels_of(handle: &Handle) -> Vec<u8> {
    let Handle::Rgba { pixels, .. } = handle else { panic!("a tile is of pixels") };
    pixels.to_vec()
}

/// A map's file `across` pixels a side: a dome, taller by `which`.
fn a_wide_map(which: usize, across: usize) -> Vec<u8> {
    let half = (across / 2) as f32;
    maps::tests::exr_of(across, across, move |x, y| {
        let (u, v) = (x as f32 / half - 1.0, y as f32 / half - 1.0);
        let dome = (1.0 - (u * u + v * v) / 0.6).max(0.0);
        // Rough, so that its file is not squeezed to nothing.
        let rough = ((x * 7919 + y * 104_729) % 1009) as f32 * 1e-5;
        (0.0, 0.0, dome * (0.5 + which as f32 * 0.05) + rough)
    })
}

/// How long the first view of a palette of 24 brushes, each with a picture of
/// about 1 MB, holds the window. A measurement, run by hand in release:
/// `HANI_CARGO_ALONE=1 scripts/cargo-serial.sh test --release -p hani-app --
/// --ignored --nocapture what_the_first_view_of_the_palette_costs`.
#[test]
#[ignore = "a measurement, not a claim: run by hand, in release"]
fn what_the_first_view_of_the_palette_costs() {
    let (_scratch, mut app) = at_the_palette_of_files("the-first-view");
    drop(app.view());
    let mut files = Vec::new();
    for which in 0..24 {
        let mut state = (which as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        // Noise, which is not squeezed.
        let picture = image::GrayImage::from_fn(1020, 1020, |_, _| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            image::Luma([(state >> 32) as u8])
        });
        let mut bytes = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut bytes, image::ImageFormat::Png).expect("a png writes");
        let bytes = bytes.into_inner();
        let (name, _) =
            brush_pictures::take_in(&format!("noise {which}.png"), &bytes).expect("a picture");
        app.studio.presets.list.push(a_brush_of_picture(name));
        files.push(bytes);
    }
    let median = |mut each: Vec<f64>| {
        each.sort_by(f64::total_cmp);
        format!("{:.0} ms ({:.0} to {:.0})", each[each.len() / 2], each[0], each[each.len() - 1])
    };
    let took = |work: &mut dyn FnMut()| {
        let begun = web_time::Instant::now();
        work();
        begun.elapsed().as_secs_f64() * 1000.0
    };
    let (mut views, mut settled, mut hashed) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..9 {
        brush_pictures::forget_kept();
        app.pictures.forget_the_library();
        views.push(took(&mut || drop(app.view())));
        settled.push(took(&mut || library::library().wait_until_hashed()));
        hashed.push(took(&mut || {
            for file in &files {
                std::hint::black_box(crate::sha256::Hash::of(file));
            }
        }));
    }
    eprintln!(
        "24 pictures of {} bytes: the first view {}, hashed {} after it; hashing them alone {}",
        files[0].len(),
        median(views),
        median(settled),
        median(hashed)
    );
}

/// The memory this process has in hand, in MiB, where the system says.
fn resident() -> f64 {
    let said = std::fs::read_to_string("/proc/self/statm").unwrap_or_default();
    let pages: f64 = said.split(' ').nth(1).and_then(|word| word.parse().ok()).unwrap_or(0.0);
    pages * 4096.0 / f64::from(1 << 20)
}

/// What is held once every map of a library was taken up, every size of it
/// built, and every model and brush picture of it asked for; and what a frame
/// of the brush palette and of the paint rack costs. A measurement, run by hand
/// in release: `HANI_CARGO_ALONE=1 scripts/cargo-serial.sh test --release -p
/// hani-app -- --ignored --nocapture what_the_caches_hold`.
#[test]
#[ignore = "a measurement, not a claim: run by hand, in release"]
fn what_the_caches_hold() {
    let mut app = app();
    app.page = None;
    let begun = resident();
    let mut before = begun;
    let mut told = |what: &str| {
        let now = resident();
        eprintln!("{what}: {:+.0} MiB, {:.0} in all", now - before, now - begun);
        before = now;
    };
    for map in hani_core::solid::BuiltInMap::ALL {
        maps::relief(MapOf::BuiltIn(map)).expect("a shape").build();
    }
    told("the 3 maps that come with it");
    for which in 0..6 {
        let bytes = a_leaning_map(which, 3.0);
        let name = maps::take_in(&format!("leans {which}.exr"), &bytes).expect("a map");
        maps::relief(MapOf::Named(name)).expect("a shape").build();
    }
    told("6 maps that lean 3 half-widths past their square");
    for which in 0..24 {
        let gear = models::tests::gear_obj(8 + which, 9.0, 12.0, 4.0);
        let name = models::keep(&format!("gear {which}"), gear.as_bytes(), "obj").expect("kept");
        models::ready(name, Fineness::Preview, ROOMY).expect("ready");
        app.model_picture(Model::Kept(name)).expect("a picture");
    }
    told("24 models, and their pictures");
    for which in 0..100 {
        let bytes = a_picture_file(which, 512);
        brush_pictures::take_in(&format!("picture {which}.png"), &bytes).expect("a picture");
    }
    told("100 brush pictures of 512 pixels a side");

    a_rack_of(&mut app, 200);
    let drawn = !pressing::stands_down("what a frame costs");
    for (what, workspace) in
        [("the brush palette", Workspace::Sculpt), ("a rack of 200", Workspace::Paint)]
    {
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(workspace)));
        app.menu = Some(OpenMenu::Palette(glam::Vec2::new(300.0, 200.0)));
        drop(app.view());
        let mut views = Vec::new();
        let mut frames = Vec::new();
        for _ in 0..200 {
            let begun = web_time::Instant::now();
            let view = app.view();
            views.push(begun.elapsed().as_secs_f64() * 1000.0);
            if drawn {
                drop(Screen::of(view));
                frames.push(begun.elapsed().as_secs_f64() * 1000.0);
            }
        }
        for (part, mut each) in [("the view", views), ("laid out too", frames)] {
            each.sort_by(f64::total_cmp);
            if let (Some(middle), Some(most)) = (each.get(each.len() / 2), each.last()) {
                eprintln!("{what}, {part}: {middle:.3} ms, {most:.3} at most");
            }
        }
        told(what);
    }
    let mib = |bytes: usize| bytes as f64 / f64::from(1 << 20);
    let kept = [models::weight(), maps::most_weight_and_made().1].map(mib);
    let pictures = mib(brush_pictures::most_weight_and_made().1);
    eprintln!("kept: models {:.0} MiB, maps {:.0}, pictures {pictures:.0}", kept[0], kept[1]);
    let freed = let_what_is_kept_go();
    told(&format!("what is kept let go, {:.0} MiB of it free", mib(freed as usize)));
}
