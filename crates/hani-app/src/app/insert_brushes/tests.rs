// SPDX-License-Identifier: AGPL-3.0-only

use super::super::test_support::{app_of_its_own, solid_voxels};
use super::*;
use crate::app::read_room::ROOMY;
use crate::message::{PointerButton, PointerEvent};
use glam::{Vec2, Vec3};
use hani_core::solid::Form;
use hani_core::testing::same_field;
use proptest::prelude::*;

const SIZE: iced::Vector = iced::Vector { x: 800.0, y: 600.0 };
const MIDDLE: Vec2 = Vec2::new(400.0, 300.0);

fn app() -> Hani {
    Hani::with_tablet(crate::tablet::Tablet::inert())
}

fn update(app: &mut Hani, message: Message) {
    drop(app.update(message));
    // As if a frame followed: a move waits for one. See `pointer_in`.
    app.handle_moves();
}

fn send(app: &mut Hani, message: ModelsMessage) {
    update(app, Message::Models(message));
}

/// A drag from one pixel to another, in a dozen moves, and what it placed
/// taken as done, as the next press would take it.
fn drag(app: &mut Hani, from: Vec2, to: Vec2) {
    let at = |point: Vec2| iced::Vector::new(point.x, point.y);
    update(
        app,
        Message::Pointer(PointerEvent::Pressed {
            button: PointerButton::Left,
            position: at(from),
            size: SIZE,
        }),
    );
    for step in 1..=12 {
        let position = at(from.lerp(to, step as f32 / 12.0));
        update(app, Message::Pointer(PointerEvent::Moved { position, size: SIZE }));
    }
    update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
    app.finish_placed();
}

/// Take up the palette's brush called `name`.
fn take(app: &mut Hani, name: &str) {
    let at = app
        .studio
        .presets
        .palette()
        .iter()
        .position(|(preset, _)| preset.name == name)
        .unwrap_or_else(|| panic!("no brush called {name}"));
    update(app, Message::Studio(StudioMessage::PresetChosen(at)));
}

/// Make an insert brush called `name` and have it in hand.
fn new_brush(app: &mut Hani, name: &str) {
    update(app, Message::Studio(StudioMessage::PresetNamed(name.to_string())));
    send(app, ModelsMessage::NewBrush);
}

/// The palette's brush called `name`.
fn kept<'a>(app: &'a Hani, name: &str) -> &'a Preset {
    app.studio
        .presets
        .list
        .iter()
        .find(|preset| preset.name == name)
        .unwrap_or_else(|| panic!("no brush of the user's called {name}"))
}

/// A gear kept as a model under a name no other test uses.
fn kept_gear(name: &str, teeth: usize) -> MapName {
    let obj = super::super::models::tests::gear_obj(teeth, 9.0, 12.0, 4.0);
    models::keep(name, obj.as_bytes(), "obj").expect("kept")
}

/// The five shapes are *Simple shapes*, one button with a row of five,
/// the ball in hand; each, chosen from the row, sets down what it set down
/// when it was a button of its own; and it comes with the application, so
/// nothing is added to it or taken out.
#[test]
fn the_five_shapes_are_simple_shapes_and_each_sets_down_what_it_did() {
    let mut app = app();
    let palette = app.studio.presets.palette();
    for gone in ["Ball", "Knob", "Box", "Cylinder", "Cone", "Ring"] {
        assert!(palette.iter().all(|(preset, _)| preset.name != gone), "{gone} is still a button");
    }
    drop(palette);
    take(&mut app, SIMPLE_SHAPES);
    assert_eq!(app.inserts.what, Some(Insert::Shape(Form::Ball)));
    let group = app.inserts.group.clone().expect("an insert brush in hand");
    assert_eq!(group.models, models::simple_shapes());
    assert_eq!(app.live_brush_name(), "SIMPLE SHAPES");
    assert!(app.models_block().is_some() && app.model_row().is_some());
    for form in Form::ALL {
        send(&mut app, ModelsMessage::Chosen(Model::BuiltIn(form)));
        assert_eq!(app.inserts.what, Some(Insert::Shape(form)));
        // Still the brush on the palette, and not "changed".
        assert_eq!(app.live_brush_name(), "SIMPLE SHAPES", "{form:?}");
        assert!(app.changed_from().is_none(), "{form:?}");
        let mut chosen = self::app();
        take(&mut chosen, SIMPLE_SHAPES);
        send(&mut chosen, ModelsMessage::Chosen(Model::BuiltIn(form)));
        drag(&mut chosen, MIDDLE, MIDDLE + Vec2::new(40.0, 0.0));
        // As a button of its own did: the shape taken up with the same
        // settings.
        let mut button = self::app();
        update(&mut button, Message::Add(AddMessage::Chosen(Some(Insert::Shape(form)))));
        update(&mut button, Message::Add(AddMessage::LiftChanged(chosen.inserts.lift)));
        update(&mut button, Message::Add(AddMessage::BlendChanged(chosen.inserts.blend)));
        drag(&mut button, MIDDLE, MIDDLE + Vec2::new(40.0, 0.0));
        assert!(solid_voxels(&chosen) > solid_voxels(&self::app()), "{form:?} set nothing down");
        assert!(
            same_field(chosen.doc.active_volume(), button.doc.active_volume()),
            "{form:?} chosen from the row set down something else"
        );
    }
    // Nothing goes into it, and nothing comes out.
    send(&mut app, ModelsMessage::BodyAdded);
    assert!(app.status.contains("comes with the application"), "{}", app.status);
    send(&mut app, ModelsMessage::Removed);
    assert_eq!(app.inserts.group.as_ref().map(|group| group.models.len()), Some(5));
    // A model not of it is not taken in hand from the row.
    let stranger = kept_gear("Stranger to simple shapes", 5);
    send(&mut app, ModelsMessage::Chosen(Model::Kept(stranger)));
    assert_ne!(app.inserts.what, Some(Insert::Model(stranger)));
}

/// **A new insert brush, the body of the sculpt added to it, a new
/// document, and the model set down there and baked in.** Its shape only:
/// what is set down carries no paint.
#[test]
fn a_body_added_to_a_new_insert_brush_is_set_down_in_a_new_document() {
    let mut app = app();
    let name = "Knobs for a new document";
    new_brush(&mut app, name);
    assert_eq!(app.status, format!("insert brush made: {name}"));
    assert_eq!(app.inserts.what, Some(Insert::Nothing), "a brush with nothing in it");
    assert_eq!(app.live_brush_name(), name.to_uppercase());
    assert!(kept(&app, name).models.is_empty());
    assert!(app.studio.preset_name.is_empty(), "the name typed was left");
    // A press with nothing in it sets nothing down.
    let before = solid_voxels(&app);
    drag(&mut app, MIDDLE, MIDDLE + Vec2::new(40.0, 0.0));
    assert_eq!(solid_voxels(&app), before);
    // Made again under the same name: refused.
    new_brush(&mut app, name);
    assert!(app.status.contains("already"), "{}", app.status);

    // The body, under a name of its own, painted a little.
    let body = app.doc.active();
    let body_name = "The knob body";
    update(&mut app, Message::BodyRenameBegan(body));
    update(&mut app, Message::BodyRenameEdited(body_name.to_string()));
    update(&mut app, Message::BodyRenameSubmitted);
    assert_eq!(app.doc.node(body).map(|node| node.name.as_str()), Some(body_name));
    let everywhere = glam::IVec3::splat(400);
    app.doc
        .active_volume_mut()
        .edit_paint(-everywhere, everywhere, |_, _, _, _| [200, 10, 10, 255]);
    assert!(!app.doc.active_volume().paint().is_empty(), "the body was not painted");
    send(&mut app, ModelsMessage::BodyAdded);
    let model = match app.inserts.what {
        Some(Insert::Model(model)) => model,
        other => panic!("the body is not in hand: {other:?}, {}", app.status),
    };
    assert!(model.as_str().starts_with(body_name), "{}", model.as_str());
    assert_eq!(app.status, format!("{} added to {name}", model.as_str()));
    assert_eq!(kept(&app, name).models, vec![Model::Kept(model)], "the brush file lists it");
    assert_eq!(app.live_brush_name(), name.to_uppercase(), "adding changed the brush in hand");
    // Kept as a `.hani` of its shape: read back, its field is the body's.
    let item =
        library::library().find(library::Kind::Shape, model).expect("in the library").clone();
    assert_eq!(item.extension, models::HANI);
    let ready = models::ready(model, Fineness::Preview, ROOMY).expect("made ready");
    assert!(same_field(&ready.volume, app.doc.active_volume()), "the field was not kept exactly");
    assert!(ready.volume.paint().is_empty(), "the paint was kept");

    // A new document: the model goes on being there to set down, and is
    // set down there, placed and then baked in.
    app.reset_sculpt();
    let fresh = solid_voxels(&app);
    drag(&mut app, MIDDLE, MIDDLE + Vec2::new(30.0, 0.0));
    assert_eq!(app.doc.body_count(), 1, "it was not baked in");
    assert!(solid_voxels(&app) > fresh, "nothing was set down in the new document");
    // Two undos take it back: the join, and the placing, as for a shape.
    update(&mut app, Message::Undo);
    update(&mut app, Message::Undo);
    assert_eq!(solid_voxels(&app), fresh, "the set-down was not taken back");
    // Taken up again from the palette, the model is in hand.
    take(&mut app, "Draw");
    take(&mut app, name);
    assert_eq!(app.inserts.what, Some(Insert::Model(model)));
    let painted = app.doc.active_volume().paint().is_empty();
    drag(&mut app, MIDDLE, MIDDLE + Vec2::new(30.0, 0.0));
    assert_eq!(app.doc.active_volume().paint().is_empty(), painted, "paint came with it");
    // The exemplar is the bytes that were kept, whatever was made of it.
    let located = library::library().locate(library::Kind::Shape, model).expect("there");
    assert_eq!(Hash::of(&located.at.bytes().expect("bytes")), item.hash);
}

/// Models taken in from files, chosen from the row, renamed, taken out:
/// the one in hand is always one of the brush's, the brush's file follows,
/// and the last taken out leaves nothing in hand.
#[test]
fn the_model_in_hand_is_chosen_from_the_row_and_taken_out() {
    let mut app = app();
    let name = "Gears chosen, taken out";
    new_brush(&mut app, name);
    let (spur, bevel) =
        (kept_gear("Spur gear of the row test", 8), kept_gear("Bevel gear of the row test", 11));
    send(&mut app, ModelsMessage::FileTaken(Some(Ok(spur))));
    send(&mut app, ModelsMessage::FileTaken(Some(Ok(bevel))));
    assert_eq!(app.inserts.what, Some(Insert::Model(bevel)), "the last added is not in hand");
    assert_eq!(kept(&app, name).models, vec![Model::Kept(spur), Model::Kept(bevel)]);
    // The same again is not there twice.
    send(&mut app, ModelsMessage::FileTaken(Some(Ok(spur))));
    assert_eq!(kept(&app, name).models.len(), 2);

    // Chosen from the row, in the palette at the pointer: it is in hand,
    // and the palette is put away.
    update(&mut app, Message::Studio(StudioMessage::PaletteToggled));
    assert!(app.studio.popup.is_some());
    drop(app.palette_popup().expect("the palette at the pointer"));
    assert!(app.popup_models_height(450.0) > 0.0);
    send(&mut app, ModelsMessage::Chosen(Model::Kept(bevel)));
    assert_eq!(app.inserts.what, Some(Insert::Model(bevel)));
    assert!(app.studio.popup.is_none());
    assert_eq!(app.live_brush_name(), name.to_uppercase());
    drop(app.view());

    // The model in hand is remembered for the brush, for the session.
    take(&mut app, "Clay");
    take(&mut app, name);
    assert_eq!(app.inserts.what, Some(Insert::Model(bevel)));

    // Renamed: the brush says the new name, and the old one still finds it.
    send(&mut app, ModelsMessage::Named("Bevel renamed in the row test".to_string()));
    send(&mut app, ModelsMessage::Renamed);
    let renamed = MapName::new("Bevel renamed in the row test").expect("a name");
    assert_eq!(app.inserts.what, Some(Insert::Model(renamed)), "{}", app.status);
    assert_eq!(kept(&app, name).models, vec![Model::Kept(spur), Model::Kept(renamed)]);
    let library = library::library();
    let hash = |model: MapName| library.find(library::Kind::Shape, model).map(|item| item.hash);
    assert_eq!(hash(bevel), hash(renamed));
    drop(library);

    // Taken out: the next is in hand, and the last leaves none.
    send(&mut app, ModelsMessage::Removed);
    assert_eq!(app.inserts.what, Some(Insert::Model(spur)));
    assert_eq!(kept(&app, name).models, vec![Model::Kept(spur)]);
    send(&mut app, ModelsMessage::Removed);
    assert_eq!(app.inserts.what, Some(Insert::Nothing));
    assert!(kept(&app, name).models.is_empty());
    assert!(app.status.contains("taken out of"), "{}", app.status);
    send(&mut app, ModelsMessage::Removed);
    assert!(app.status.contains("no model in hand"), "{}", app.status);
    // Taken out of the brush, it is still in the library.
    assert!(library::library().find(library::Kind::Shape, spur).is_some());
}

/// A model over the limit is refused with its size and the limit on the
/// status line, and nothing is added. A byte over, the two are said in
/// bytes, since in megabytes they would read alike.
#[test]
fn a_model_over_the_limit_is_refused_on_the_status_line() {
    let mut app = app();
    let name = "Brush for the huge model";
    new_brush(&mut app, name);
    let huge = vec![b' '; models::MOST_MESH_BYTES as usize + 1];
    let refused = models::keep_file("Huge thing.stl", &huge, ROOMY);
    send(&mut app, ModelsMessage::FileTaken(Some(refused.map(|_| unreachable!()))));
    assert_eq!(
        app.status,
        "that file cannot be a model: Huge thing is 67,108,865 bytes, over the 67,108,864 bytes a model may be"
    );
    assert!(kept(&app, name).models.is_empty());
    assert_eq!(app.inserts.what, Some(Insert::Nothing));
}

/// A brush that names one of the five shapes and no models takes up
/// *Simple shapes*'s five with that one in hand.
#[test]
fn a_brush_naming_a_shape_takes_up_the_five() {
    let mut app = app();
    let old = Presets::parse("Post = brush:Draw, add:Cone, join:2, lift:1\n");
    for preset in old.list {
        assert!(app.studio.presets.put(preset));
    }
    take(&mut app, "Post");
    assert_eq!(app.inserts.what, Some(Insert::Shape(Form::Cone)));
    assert_eq!((app.inserts.lift, app.inserts.blend), (1.0, 2.0));
    let group = app.inserts.group.clone().expect("an insert brush");
    assert_eq!(group.models, models::simple_shapes());
    assert_eq!(app.live_brush_name(), "POST");
    send(&mut app, ModelsMessage::Chosen(Model::BuiltIn(Form::Box)));
    assert_eq!(app.inserts.what, Some(Insert::Shape(Form::Box)));
    assert_eq!(app.live_brush_name(), "POST");
    // And written back, it is the line it was.
    assert_eq!(
        kept(&app, "Post").line(),
        "Post = brush:Draw, falloff:Smooth, add:Cone, join:2, lift:1\n"
    );
}

/// **Set down twice at two sizes it is what it is set down once at each**:
/// a model made from a mesh is made again from its exemplar at the size it
/// is set down at, and never from what was made for another, so nothing
/// wears with use. As a body of its own, so each set-down is a body to
/// compare.
#[test]
fn a_model_set_down_at_two_sizes_is_what_each_is_alone() {
    let name = "Gears at two sizes";
    let gear = kept_gear("Gear set down at two sizes", 9);
    let set_down = |app: &mut Hani, at: Vec2, pixels: f32| -> hani_core::Volume {
        let before: Vec<hani_core::NodeId> = app.doc.nodes().iter().map(|node| node.id).collect();
        drag(app, at, at + Vec2::new(pixels, 0.0));
        assert_eq!(app.doc.node_count(), before.len() + 1, "{}", app.status);
        let added = app.doc.nodes().iter().find(|node| !before.contains(&node.id)).expect("a body");
        added.volume().expect("a field").shape_only()
    };
    let in_hand = |app: &mut Hani| {
        new_brush(app, name);
        send(app, ModelsMessage::FileTaken(Some(Ok(gear))));
        update(app, Message::Add(AddMessage::SeparateToggled(true)));
    };
    let mut twice = app();
    in_hand(&mut twice);
    let small = set_down(&mut twice, Vec2::new(330.0, 230.0), 25.0);
    let large_after_small = set_down(&mut twice, MIDDLE + Vec2::new(30.0, 40.0), 60.0);
    // Made three times from its exemplar: for the drag, and at each size.
    let hash = library::library().find(library::Kind::Shape, gear).expect("kept").hash;
    assert_eq!(models::times_made(hash), 3, "it was not made again for the second size");
    models::forget_made();
    // In folders of its own, where no brush has the name.
    let mut once = app_of_its_own();
    in_hand(&mut once);
    let large = set_down(&mut once, MIDDLE + Vec2::new(30.0, 40.0), 60.0);
    assert!(
        same_field(&large, &large_after_small),
        "set down after another size, it differs: {:?} {:?} {:?} {:?}",
        large.surface_bounds(),
        large_after_small.surface_bounds(),
        large.voxel_size(),
        large_after_small.voxel_size()
    );
    models::forget_made();
    let mut alone = app_of_its_own();
    in_hand(&mut alone);
    let small_alone = set_down(&mut alone, Vec2::new(330.0, 230.0), 25.0);
    assert!(same_field(&small, &small_alone));
    // One undo takes a body of its own back.
    let bodies = twice.doc.body_count();
    update(&mut twice, Message::Undo);
    assert_eq!(twice.doc.body_count(), bodies - 1);
}

/// With the mirror on, a model is set down on both sides, as a shape is.
#[test]
fn a_model_is_mirrored() {
    let mut app = app();
    new_brush(&mut app, "Mirrored gears");
    send(&mut app, ModelsMessage::FileTaken(Some(Ok(kept_gear("Mirrored gear", 7)))));
    update(&mut app, Message::SymmetryAxisToggled(hani_core::MirrorAxis::X));
    update(&mut app, Message::Add(AddMessage::SeparateToggled(true)));
    let at = Vec2::new(480.0, 300.0);
    drag(&mut app, at, at + Vec2::new(25.0, 0.0));
    let added = app.doc.nodes().iter().rev().find(|node| node.is_body()).expect("a body");
    let (low, high) = added.volume().expect("a field").surface_bounds().expect("a surface");
    assert!(low.x < -3.0 && high.x > 3.0, "not on both sides: {low} to {high}");
    assert!((low.x + high.x).abs() < 1.0, "not mirrored: {low} to {high}");
}

/// The panel and the palette at the pointer build with an insert brush in
/// hand: one with models, one with none, and *Simple shapes*.
#[test]
fn the_panel_and_the_palette_build_with_an_insert_brush_in_hand() {
    let mut app = app();
    new_brush(&mut app, "Brush for the views");
    update(&mut app, Message::Studio(StudioMessage::PaletteToggled));
    drop(app.view());
    drop(app.place_controls());
    send(&mut app, ModelsMessage::FileTaken(Some(Ok(kept_gear("Gear for the views", 6)))));
    update(&mut app, Message::Studio(StudioMessage::PaletteToggled));
    drop(app.view());
    drop(app.place_controls());
    drop(app.palette_blocks());
    take(&mut app, SIMPLE_SHAPES);
    update(&mut app, Message::Studio(StudioMessage::PaletteToggled));
    drop(app.view());
    // And in Transform, where what is set down is a part.
    update(&mut app, Message::WorkspaceChosen(crate::message::Workspace::Transform));
    take(&mut app, "Brush for the views");
    drop(app.view());
    assert!(app.inserts.separate);
}

/// A model's picture is drawn from its field: something is there, and two
/// models are two pictures.
#[test]
fn a_model_s_picture_is_drawn_from_it() {
    let lit = |pixels: &[u8]| pixels.chunks(4).filter(|pixel| pixel[0] > 60).count();
    let ball = picture_pixels(Model::BuiltIn(Form::Ball), ROOMY).expect("a picture");
    let ring = picture_pixels(Model::BuiltIn(Form::Torus), ROOMY).expect("a picture");
    let gear =
        picture_pixels(Model::Kept(kept_gear("Gear to picture", 12)), ROOMY).expect("a picture");
    assert_eq!(ball.len(), (PICTURE_WIDTH * PICTURE_HEIGHT * 4) as usize);
    let area = (PICTURE_WIDTH * PICTURE_HEIGHT) as usize;
    for (what, pixels) in [("ball", &ball), ("ring", &ring), ("gear", &gear)] {
        assert!(lit(pixels) > area / 8, "the {what} is hardly there: {}", lit(pixels));
    }
    assert_ne!(ball, ring);
    assert_ne!(ring, gear);
    assert!(
        picture_pixels(Model::Kept(MapName::new("Never kept anywhere").expect("a name")), ROOMY)
            .is_none()
    );
}

/// A picture of a model kept as a project goes by the ceiling as it is now:
/// not shown once the ceiling is under what the model is charged, shown again
/// when it is raised, and drawn once for as long as it does not change. So is
/// the picture on its brush's button, which is bare without it (issue 607).
#[test]
fn a_kept_model_s_pictures_follow_the_ceiling() {
    let mut app = app();
    // A body no other test keeps: the library is one for them all, and gives
    // the same bytes the name they were kept under first.
    let before = solid_voxels(&app);
    drag(&mut app, MIDDLE, MIDDLE + Vec2::new(40.0, 0.0));
    assert_ne!(solid_voxels(&app), before, "the body is the one every test begins with");
    new_brush(&mut app, "Pictured under a ceiling");
    send(&mut app, ModelsMessage::BodyAdded);
    let Some(Insert::Model(name)) = app.inserts.what else { panic!("the body was not added") };
    let shown = |room| picture(Model::Kept(name), room).map(|handle| handle.id());
    let high = shown(ROOMY).expect("a picture under the shipped ceiling");
    assert_eq!(shown(ROOMY), Some(high), "the picture was drawn twice");
    assert_eq!(shown(ReadRoom::under(1)), None, "a model past the ceiling shows its picture");
    assert!(shown(ROOMY).is_some(), "raised again, the ceiling shows no picture");

    let line = "Pictured = brush:Draw, add:ball";
    let mut preset = super::super::presets::Presets::parse(line).list.remove(0);
    let button = |preset: &Preset, room| super::super::swatch::handle(preset, room).id();
    assert_eq!(button(&preset, ROOMY), button(&preset, ReadRoom::under(1)), "a shape is no model");
    preset.add.as_mut().expect("an insert brush").what = super::super::adding::Kind::Model(name);
    let high = button(&preset, ROOMY);
    assert_eq!(button(&preset, ROOMY), high, "the button was drawn twice");
    assert_ne!(button(&preset, ReadRoom::under(1)), high, "a refused model stays on the button");
}

/// The pictures to look at: a row of models, written where
/// `HANI_DUMP_FRAMES` says as `models-<name>.png`, and a gear set down on
/// the ball written there as `gear-on-the-ball.hani` for the offscreen
/// renderer (`hani-gpu`'s `a_hani_file_to_look_at`).
#[test]
#[ignore = "pictures to look at, run by hand with HANI_DUMP_FRAMES set"]
fn pictures_of_models_to_look_at() {
    let Some(directory) = std::env::var_os("HANI_DUMP_FRAMES") else {
        return;
    };
    let directory = std::path::PathBuf::from(directory);
    let mut app = app();
    let shown: Vec<(String, Model)> = models::simple_shapes()
        .into_iter()
        .map(|model| (model.label().to_string(), model))
        .chain([
            ("Spur gear".to_string(), Model::Kept(kept_gear("Spur gear to look at", 12))),
            ("Small gear".to_string(), Model::Kept(kept_gear("Small gear to look at", 6))),
        ])
        .collect();
    let body_model = {
        new_brush(&mut app, "Looked at");
        send(&mut app, ModelsMessage::BodyAdded);
        match app.inserts.what {
            Some(Insert::Model(model)) => Model::Kept(model),
            _ => panic!("the body was not added"),
        }
    };
    let mut row = ::image::RgbaImage::new(PICTURE_WIDTH * (shown.len() as u32 + 1), PICTURE_HEIGHT);
    for (at, (_, model)) in shown.iter().chain([&("Body".to_string(), body_model)]).enumerate() {
        let pixels = picture_pixels(*model, ROOMY).expect("a picture");
        let picture = ::image::RgbaImage::from_raw(PICTURE_WIDTH, PICTURE_HEIGHT, pixels).unwrap();
        ::image::imageops::overlay(&mut row, &picture, (at as u32 * PICTURE_WIDTH) as i64, 0);
    }
    row.save(directory.join("models-row.png")).expect("written");

    // A gear set down on the ball, baked in.
    let mut gears = self::app();
    new_brush(&mut gears, "Gears looked at");
    send(&mut gears, ModelsMessage::FileTaken(Some(Ok(kept_gear("Spur gear to look at", 12)))));
    drag(&mut gears, MIDDLE, MIDDLE + Vec2::new(70.0, 0.0));
    let mut bytes = Vec::new();
    hani_core::project::write(&mut bytes, &gears.doc, &hani_core::project::ProjectState::default())
        .expect("written");
    std::fs::write(directory.join("gear-on-the-ball.hani"), bytes).expect("written");
    // And its palette button, drawn by the brush.
    let palette = gears.studio.presets.palette();
    let (preset, _) = palette.iter().find(|(preset, _)| preset.name == "Gears looked at").unwrap();
    let swatch = super::super::swatch::pixels(preset, ROOMY);
    let picture = ::image::RgbaImage::from_raw(
        super::super::swatch::WIDTH as u32,
        super::super::swatch::HEIGHT as u32,
        swatch,
    )
    .unwrap();
    picture.save(directory.join("models-swatch.png")).expect("written");
    let _ = Vec3::ZERO;
}

/// One step of what can be done to an insert brush's models.
#[derive(Debug, Clone)]
enum Step {
    Add(Model),
    Remove(usize),
    Choose(usize),
}

fn model() -> impl Strategy<Value = Model> {
    prop_oneof![
        prop::sample::select(Form::ALL.to_vec()).prop_map(Model::BuiltIn),
        "[A-Za-z][A-Za-z0-9 _-]{0,20}[A-Za-z0-9]".prop_filter_map("a kept model's name", |name| {
            Model::named(&name).filter(|model| matches!(model, Model::Kept(_)))
        }),
    ]
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        model().prop_map(Step::Add),
        (0_usize..8).prop_map(Step::Remove),
        (0_usize..8).prop_map(Step::Choose),
    ]
}

proptest! {
    /// **A group's brush file written and read back is the same group**, in
    /// any order of adding and taking out and choosing, and **the model in
    /// hand is always one of the group's, or none when it is empty**.
    #[test]
    fn a_group_comes_back_from_its_file_and_holds_what_is_in_hand(
        steps in prop::collection::vec(step(), 0..24),
    ) {
        let mut preset = Preset::insert_brush("Any gears");
        let mut state = AddState::default();
        for step in steps {
            let setup = preset.add.expect("a brush that adds");
            match step {
                Step::Add(model) => {
                    preset.models.push(model);
                    preset.add = Some(Setup { what: model.kind(), ..setup });
                }
                Step::Remove(at) => {
                    if !preset.models.is_empty() {
                        let at = at % preset.models.len();
                        preset.models.remove(at);
                    }
                }
                Step::Choose(at) => {
                    if !preset.models.is_empty() {
                        let model = preset.models[at % preset.models.len()];
                        preset.add = Some(Setup { what: model.kind(), ..setup });
                    }
                }
            }
            preset = preset.settled();
            let what = preset.add.expect("a brush that adds").what;
            match Model::of_kind(what) {
                Some(model) => prop_assert!(preset.models.contains(&model)),
                None => prop_assert!(preset.models.is_empty() && what == super::super::adding::Kind::Nothing),
            }
            let back = Presets::parse(&preset.line());
            prop_assert_eq!(&back.list, &vec![preset.clone()]);
            // Held in hand, the same.
            let setup = state.hold_group(&preset, preset.add.expect("adds"));
            state.what = Some(match setup.what {
                super::super::adding::Kind::Shape(form) => Insert::Shape(form),
                super::super::adding::Kind::Model(name) => Insert::Model(name),
                _ => Insert::Nothing,
            });
            state.hold_group_for(state.what.expect("in hand"));
            let group = state.group.as_ref().expect("held");
            match model_of(state.what.expect("in hand")) {
                Some(model) => prop_assert!(group.models.contains(&model)),
                None => prop_assert!(group.models.is_empty()),
            }
        }
    }
}

/// In Sculpt a model added is placed, to be moved before it is joined, and
/// a model taken out with Ctrl held is made at once, one undo, as a shape
/// is (`app/placed.rs`).
#[test]
fn a_model_added_is_placed_and_one_cut_is_made_at_once() {
    let press = |app: &mut Hani, at: Vec2| {
        let position = iced::Vector::new(at.x, at.y);
        update(
            app,
            Message::Pointer(PointerEvent::Pressed {
                button: PointerButton::Left,
                position,
                size: SIZE,
            }),
        );
    };
    let release = |app: &mut Hani, from: Vec2| {
        for step in 1..=8 {
            let at = from + Vec2::new(4.0 * step as f32, 0.0);
            let position = iced::Vector::new(at.x, at.y);
            update(app, Message::Pointer(PointerEvent::Moved { position, size: SIZE }));
        }
        update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
    };
    let mut app = app();
    new_brush(&mut app, "Placed and cut gears");
    send(&mut app, ModelsMessage::FileTaken(Some(Ok(kept_gear("Gear placed and cut", 10)))));
    press(&mut app, MIDDLE);
    release(&mut app, MIDDLE);
    assert!(app.inserts.placed.is_some(), "an added model was not placed: {}", app.status);
    app.finish_placed();
    // Joined outside any message, with no frame after: the pick reads the
    // rows as they are now (`app/placed.rs`).
    assert_eq!(app.pick_mask().len(), app.doc.node_count());
    let before = solid_voxels(&app);
    let nodes = app.doc.node_count();
    app.control = true;
    press(&mut app, MIDDLE + Vec2::new(0.0, 60.0));
    release(&mut app, MIDDLE + Vec2::new(0.0, 60.0));
    app.control = false;
    assert!(app.inserts.placed.is_none(), "a cut model was placed: {}", app.status);
    assert_eq!(app.doc.node_count(), nodes, "the cut left a folder");
    assert!(solid_voxels(&app) < before, "nothing was cut");
    update(&mut app, Message::Undo);
    assert_eq!(solid_voxels(&app), before, "the cut was not one undo");
}

/// Joining a placed model, or placing one, and a pick straight after with
/// no frame between: the mask the pick reads is the rows' as they are,
/// whether the two come as two messages (iced hands `update` every queued
/// message before it draws) or the join is called between them. It was a
/// row out of step when `finish_placed` was called outside a message, and
/// `Document::pick`'s debug check panicked (`app/placed.rs`).
#[test]
fn a_join_and_a_pick_with_no_frame_between_read_the_rows_as_they_are() {
    let message = |app: &mut Hani, message: Message| drop(app.update(message));
    let pressed = |at: Vec2| {
        Message::Pointer(PointerEvent::Pressed {
            button: PointerButton::Left,
            position: iced::Vector::new(at.x, at.y),
            size: SIZE,
        })
    };
    let moved = |at: Vec2| {
        Message::Pointer(PointerEvent::Moved {
            position: iced::Vector::new(at.x, at.y),
            size: SIZE,
        })
    };
    let released = || Message::Pointer(PointerEvent::Released { button: PointerButton::Left });
    let mut app = app();
    new_brush(&mut app, "Gears with no frame");
    send(&mut app, ModelsMessage::FileTaken(Some(Ok(kept_gear("Gear with no frame", 13)))));
    // Placed by a press, moves and a release, as messages with no frame.
    message(&mut app, pressed(MIDDLE));
    for step in 1..=6 {
        message(&mut app, moved(MIDDLE + Vec2::new(6.0 * step as f32, 0.0)));
    }
    app.handle_moves();
    message(&mut app, released());
    assert!(app.inserts.placed.is_some(), "{}", app.status);
    assert_eq!(app.pick_mask().len(), app.doc.node_count(), "placing left the rows out of step");
    // Put away, which joins it, and at once a press with Ctrl held, which
    // picks: two messages, no frame.
    message(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert!(app.inserts.placed.is_none());
    app.control = true;
    message(&mut app, pressed(MIDDLE));
    message(&mut app, released());
    app.control = false;
    assert_eq!(app.pick_mask().len(), app.doc.node_count());
    // Placed again, and joined outside any message, then picked.
    take(&mut app, "Gears with no frame");
    message(&mut app, pressed(MIDDLE + Vec2::new(0.0, 50.0)));
    for step in 1..=6 {
        message(&mut app, moved(MIDDLE + Vec2::new(6.0 * step as f32, 50.0)));
    }
    app.handle_moves();
    message(&mut app, released());
    assert!(app.inserts.placed.is_some(), "{}", app.status);
    app.finish_placed();
    assert_eq!(app.pick_mask().len(), app.doc.node_count(), "joining left the rows out of step");
    assert!(app.pick(MIDDLE).is_some(), "the joined body is not picked");
}

/// **A model stands on its own up**: a rod kept from a body, long along
/// the sculpt's Y, set down where it is pressed reaches further out along
/// the surface's normal than across it. The same rod lent as a body of the
/// open document goes on as a lent body always has, its own Z out of the
/// surface, so lying across it. Both as a body of their own, to measure.
#[test]
fn a_model_stands_on_its_own_up_and_a_lent_body_as_before() {
    let rod = |x: f32| {
        let step = hani_core::solid::Step {
            from: Vec3::new(x, -9.0, 0.0),
            to: Vec3::new(x, 9.0, 0.0),
            radius: 2.0,
        };
        hani_core::solid::body(0.25, &[&step])
    };
    // How far the solid voxels of `volume` spread along `along`.
    let spread = |volume: &hani_core::Volume, along: Vec3| {
        let (low, high) = volume.world_bounds().expect("a body");
        let (lo, hi) = volume.voxel_bounds(low, high);
        let (mut least, mut most) = (f32::INFINITY, f32::NEG_INFINITY);
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let at = glam::IVec3::new(x, y, z);
                    if volume.sample_voxel(at) < 0.0 {
                        let along = (at.as_vec3() * volume.voxel_size()).dot(along);
                        (least, most) = (least.min(along), most.max(along));
                    }
                }
            }
        }
        most - least
    };
    let set_down = |app: &mut Hani| -> (hani_core::Volume, Vec3) {
        update(app, Message::Add(AddMessage::SeparateToggled(true)));
        let before: Vec<hani_core::NodeId> = app.doc.nodes().iter().map(|node| node.id).collect();
        drag(app, MIDDLE, MIDDLE + Vec2::new(40.0, 0.0));
        // After the drag, which told it the size of the view: the press was
        // on the ball, the active body, under the middle of the view.
        let normal = app.surface_under(MIDDLE).expect("the ball under the pointer").normalize();
        let added = app.doc.nodes().iter().find(|node| !before.contains(&node.id)).expect("a body");
        (added.volume().expect("a field").shape_only(), normal)
    };
    let reaches = |volume: &hani_core::Volume, normal: Vec3| {
        let across = normal.any_orthonormal_vector();
        let other = normal.cross(across);
        (spread(volume, normal), spread(volume, across).max(spread(volume, other)))
    };

    // A model, kept from the rod.
    let mut app = app();
    new_brush(&mut app, "Rods");
    let bytes = models::exemplar_of_body(&rod(0.0), ROOMY.ceiling()).expect("written");
    let kept = models::keep("Rod standing up", &bytes, models::HANI).expect("kept");
    send(&mut app, ModelsMessage::FileTaken(Some(Ok(kept))));
    assert_eq!(app.inserts.what, Some(Insert::Model(kept)));
    let (made, normal) = set_down(&mut app);
    let (out, across) = reaches(&made, normal);
    assert!(out > across * 2.0, "the model does not stand up: {out} out, {across} across");

    // The same rod, a body of the document far off, lent.
    let mut lent = self::app();
    let id = lent.doc.insert_body(1, 0, "Rod".to_string(), rod(160.0));
    update(&mut lent, Message::Add(AddMessage::Chosen(Some(Insert::Body(id)))));
    assert_eq!(lent.inserts.what, Some(Insert::Body(id)));
    let (made, normal) = set_down(&mut lent);
    let (out, across) = reaches(&made, normal);
    assert!(across > out * 2.0, "the lent body was stood up: {out} out, {across} across");

    // The turn buttons name the model's own axes: as it comes, +Y stands
    // out of the surface; +Z stands its front out.
    let stood = |app: &Hani, axis: Vec3| (app.inserts.standing() * axis - Vec3::Z).length() < 1e-3;
    assert!(stood(&app, Vec3::Y));
    update(&mut app, Message::Turn(crate::message::TurnMessage::Stood(4)));
    assert!(stood(&app, Vec3::Z), "+Z did not stand the model's Z up");
    update(&mut app, Message::Turn(crate::message::TurnMessage::Reset));
    assert!(stood(&app, Vec3::Y), "Reset did not stand it on its up");
    // And its front goes the way the drag goes: the frame's y.
    let front = app.inserts.standing() * Vec3::Z;
    assert!((front - Vec3::Y).length() < 1e-3, "its front is {front}");
}
