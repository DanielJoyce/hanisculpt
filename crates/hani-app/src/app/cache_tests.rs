// SPDX-License-Identifier: AGPL-3.0-only

//! What is kept to be asked for again, over the whole application (issue
//! 460). See `app/cache.rs`.

use super::adding::{Insert, Kind, Setup};
use super::cache::Cache;
use super::cache::bounds::Bounds;
use super::insert_brushes::ModelPictures;
use super::maps::{self, MapName, MapOf};
use super::models::{self, Fineness, MOST_MODELS, Model};
use super::paint_preview::PaintPictures;
use super::pictures::Pictures;
use super::presets::{self, Preset};
use super::pressing::{self, Screen};
use super::read_room::{ROOMY, let_what_is_kept_go};
use super::swatch::{MOST_TILES, Tiles};
use super::test_support::{app, app_of_its_own, press, release, update};
use super::{Hani, Message, brush_pictures, library};
use crate::message::{AddMessage, PointerEvent, StudioMessage, Workspace};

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
    app.welcome = false;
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
        update(&mut app, Message::WorkspaceChosen(workspace));
        if workspace == Workspace::Sculpt {
            update(&mut app, Message::Studio(StudioMessage::PresetChosen(shapes)));
            app.studio.popup = Some(glam::Vec2::new(300.0, 200.0));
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

    library::library().remove(library::Kind::Vector, name).expect("it was there");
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

/// The memory this process has in hand, in MiB, where the system says.
fn resident() -> f64 {
    let said = std::fs::read_to_string("/proc/self/statm").unwrap_or_default();
    let pages: f64 = said.split(' ').nth(1).and_then(|word| word.parse().ok()).unwrap_or(0.0);
    pages * 4096.0 / f64::from(1 << 20)
}

/// What is held once every map of a library was taken up, every size of it
/// built, and every model and brush picture of it asked for; and what a frame of the brush palette and of the paint rack costs. A
/// measurement, run by hand in release: `HANI_CARGO_ALONE=1
/// scripts/cargo-serial.sh test --release -p hani-app -- --ignored --nocapture
/// what_the_caches_hold`.
#[test]
#[ignore = "a measurement, not a claim: run by hand, in release"]
fn what_the_caches_hold() {
    let mut app = app();
    app.welcome = false;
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
        update(&mut app, Message::WorkspaceChosen(workspace));
        app.studio.popup = Some(glam::Vec2::new(300.0, 200.0));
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
