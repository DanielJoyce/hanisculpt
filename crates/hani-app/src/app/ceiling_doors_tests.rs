// SPDX-License-Identifier: AGPL-3.0-only

//! The doors that work out a body before they make it, held to what Save is
//! held to (issue 607): a document at the ceiling to the byte is let through
//! at each, one a byte past it is refused, and a refusal leaves everything
//! as it was. The document holds a reference picture throughout, which each
//! has to count. The roads of paint are in `ceiling_preference_tests.rs`.

use std::sync::Arc;

use super::*;
use crate::app::references::Taken;
use crate::app::test_support::*;
use crate::message::{HollowMessage, LayersMessage, PaintingMessage, ReferenceMessage};
use hani_core::paint::layers::Blend;
use hani_core::project::{charged_body, charged_mask};
use hani_core::reference::Plane;

/// All a refusal must leave as it was.
#[derive(Debug, PartialEq)]
struct Kept {
    body: BodyBytes,
    rows: usize,
    voxel_mm: f32,
    revision: u64,
    undo: bool,
    unsaved: bool,
    charged: u64,
}

fn kept(app: &Hani) -> Kept {
    Kept {
        body: body_bytes(app),
        rows: app.doc.node_count(),
        voxel_mm: app.doc.voxel_size(),
        revision: app.history.revision(),
        undo: app.history.can_undo(),
        unsaved: app.unsaved,
        charged: app.charged(),
    }
}

/// A ceiling that leaves `app`'s document room for `bytes` more.
fn with_room_for(app: &mut Hani, bytes: u64) {
    let ceiling = app.charged() + bytes;
    with_ceiling(app, ceiling);
}

/// A picture of `side` texels a side whose file is of `file` bytes, as it is
/// taken in, and what it holds: worked out here, and not asked of the door.
fn a_picture(side: u32, file: usize) -> (Taken, u64) {
    let texels = side as usize * side as usize * 4;
    let picture = hani_gpu::ReferencePicture { width: side, height: side, rgba: vec![7; texels] };
    let taken = ("front.png".to_string(), Arc::from(vec![1u8; file]), Arc::new(picture));
    (taken, (file + texels) as u64)
}

fn put_up(app: &mut Hani, plane: Plane, taken: Taken) {
    update(app, Message::Reference(ReferenceMessage::Loaded(plane, Some(Ok(taken)))));
}

/// A 10 mm ball with a coat on it, a layer over that and a mask over half of
/// it: something of all that is charged, and history to lose. The coat is
/// hidden, so that what the process holds just now is well under the charge
/// and a door that went by it would let through what Save refuses.
fn a_body_of_everything() -> Hani {
    let mut app = with_ball(10.0);
    app.page = None;
    update(&mut app, Message::BrushKindChanged(hani_core::BrushKind::Paint));
    update(&mut app, Message::Painting(PaintingMessage::Colour([200, 0, 0])));
    update(&mut app, Message::Painting(PaintingMessage::Coated));
    assert!(!app.doc.active_volume().paint().is_empty(), "nothing was coated: {}", app.status);
    update(&mut app, Message::Layers(LayersMessage::Added));
    assert_eq!(app.doc.active_volume().layers().len(), 2, "no layer was added");
    update(&mut app, Message::Layers(LayersMessage::Shown(0)));
    update(&mut app, Message::Mask(MaskMessage::Generated(MaskGenerator::Smoothness)));
    assert!(!app.doc.active_volume().mask().is_free(), "nothing was masked: {}", app.status);
    let held = app.doc.active_volume().stats().resident_bytes as u64;
    assert!(held < charged(&app) * 9 / 10, "{held} held is what is charged");
    assert!(app.history.can_undo());
    let (picture, held) = a_picture(64, 1000);
    put_up(&mut app, Plane::Top, picture);
    assert_eq!(app.charged(), charged(&app) + held, "the picture is not counted");
    app.unsaved = false;
    app
}

/// Send `act` to `app` with room for `growth` bytes less one, and see it
/// refused with nothing changed; then with room for all of them, and see it
/// go through. `through` is whether it did.
fn holds_to_the_byte(
    door: &str,
    mut app: Hani,
    growth: u64,
    act: impl Fn(&mut Hani),
    through: impl Fn(&Hani) -> bool,
) {
    assert!(growth > 0, "{door}: the fixture asks for nothing");
    let before = kept(&app);
    with_ceiling(&mut app, before.charged + growth - 1);
    act(&mut app);
    assert!(!through(&app), "{door} went through past the ceiling: {}", app.status);
    assert!(app.status.contains("ceiling"), "{door} was refused without saying why");
    assert_eq!(kept(&app), before, "{door} was refused and something changed");

    with_ceiling(&mut app, before.charged + growth);
    act(&mut app);
    assert!(through(&app), "{door} was refused at the ceiling: {}", app.status);
}

#[test]
fn a_copy_of_a_body_holds_to_the_charge() {
    let app = a_body_of_everything();
    let growth = charged_body(app.doc.active_volume()).total();
    holds_to_the_byte(
        "a copy",
        app,
        growth,
        |app| {
            let id = app.doc.active();
            update(app, Message::Outliner(OutlinerMessage::Selected(id)));
            update(app, Message::Outliner(OutlinerMessage::Duplicated));
        },
        |app| app.doc.body_count() == 2,
    );
}

/// Extract and Peel off, which add a body made from another. Peeled off, the
/// body it is taken from is not touched before the ceiling is asked.
#[test]
fn a_plate_extracted_or_peeled_off_holds_to_the_charge() {
    for peel in [false, true] {
        let extract = |app: &mut Hani| {
            let changes = [HollowMessage::PeelChosen(peel), HollowMessage::ExtractApplied];
            for change in changes {
                update(app, Message::Hollow(change));
            }
        };
        let mut made = a_body_of_everything();
        let before = charged(&made);
        extract(&mut made);
        assert_eq!(made.doc.body_count(), 2, "{}", made.status);
        let growth = charged(&made) - before;
        let through = |app: &Hani| app.doc.body_count() == 2;
        let door = if peel { "a plate peeled off" } else { "a plate" };
        holds_to_the_byte(door, a_body_of_everything(), growth, extract, through);
    }
}

#[test]
fn the_gizmo_holds_to_the_charge() {
    let app = a_body_of_everything();
    let growth = charged_body(app.doc.active_volume()).total();
    let arm = |app: &mut Hani| {
        if let Err(why) = app.arm_gizmo() {
            app.status = Status::refused(why);
        }
    };
    holds_to_the_byte("the gizmo", app, growth, arm, |app| app.gizmo.is_some());
}

/// A folder's gizmo holds every body under it twice, and scales them all at
/// once: the largest scale is the one they all fit at together.
#[test]
fn a_folders_gizmo_holds_to_the_charge_of_all_its_bodies() {
    let mut app = a_body_of_everything();
    let first = app.doc.active();
    update(&mut app, Message::Outliner(OutlinerMessage::Duplicated));
    let copy = app.doc.active();
    assert_ne!(first, copy, "nothing was duplicated: {}", app.status);
    let (folder, _) = app.doc.group(first, "Pair").expect("room for a folder");
    app.doc.move_to_folder(copy, Some(folder)).expect("moved");
    let bodies = [first, copy];
    let charge = |app: &Hani, body| charged_body(app.doc.volume(body).expect("a body"));
    let growth = charge(&app, bodies[0]).total() + charge(&app, bodies[1]).total();

    let largest = {
        with_room_for(&mut app, growth * 4);
        app.arm_group_gizmo(folder).expect("there is room");
        let largest = app.gizmo.take().expect("armed").max_scale;
        let least_alone = bodies
            .iter()
            .map(|body| app.largest_scale_that_fits(charge(&app, *body)))
            .fold(f32::MAX, f32::min);
        assert!(largest < least_alone, "{largest} is what one body fits at, {least_alone}");
        largest
    };
    assert!(largest > 1.0, "room for four of them and no scale is offered");

    let arm = move |app: &mut Hani| {
        if let Err(why) = app.arm_group_gizmo(folder) {
            app.status = Status::refused(why);
        }
    };
    holds_to_the_byte("a folder's gizmo", app, growth, arm, |app| app.gizmo.is_some());
}

#[test]
fn a_masks_filter_and_a_generated_mask_hold_to_the_charge() {
    let app = a_body_of_everything();
    let growth = charged_mask(app.doc.active_volume().mask());
    assert_eq!(growth, charged_body(app.doc.active_volume()).mask);
    let blur = |app: &mut Hani| update(app, Message::Mask(MaskMessage::AmountChanged(1.0)));
    holds_to_the_byte("a mask's filter", app, growth, blur, |app| app.mask_grab.is_some());

    let app = with_ball(10.0);
    let recipe = app.recipe_for(MaskGenerator::Smoothness);
    let growth = app.doc.active_volume().generated_mask_demand(recipe) as u64;
    let made = |app: &mut Hani| {
        update(app, Message::Mask(MaskMessage::Generated(MaskGenerator::Smoothness)))
    };
    let through = |app: &Hani| !app.doc.active_volume().mask().is_free();
    holds_to_the_byte("a generated mask", app, growth, made, through);
}

/// The largest shape a drag may set down is worked out from the room the
/// charge leaves, not from what the process holds just now, which is less
/// where layers are hidden or not put together yet.
#[test]
fn the_largest_shape_to_set_down_goes_by_the_charge() {
    let mut app = a_body_of_everything();
    let least = {
        with_room_for(&mut app, 0);
        app.largest_insert_mm()
    };
    assert_eq!(least, MAX_RADIUS_VOXELS * app.doc.voxel_size(), "with no room, a brush's size");
    with_room_for(&mut app, 4 << 30);
    let one = app.largest_insert_mm();
    with_room_for(&mut app, 16 << 30);
    let four = app.largest_insert_mm();
    assert!(one > least && (four / one - 2.0).abs() < 1e-3, "{least}, {one}, {four}");

    // The layer shown again is charged what it was hidden, and holds more.
    update(&mut app, Message::Layers(LayersMessage::Shown(0)));
    with_room_for(&mut app, 4 << 30);
    let shown = app.largest_insert_mm();
    update(&mut app, Message::Layers(LayersMessage::Shown(0)));
    with_room_for(&mut app, 4 << 30);
    assert!(shown > least, "{shown} is the least there is, whatever the room");
    assert_eq!(app.largest_insert_mm(), shown, "hiding a layer made room");
}

/// The resample's end, which begins it again where it came to too much.
fn settle_long_work_begun_again(app: &mut Hani) {
    let mut times = 0;
    while app.long_work.is_running() {
        app.long_work.wait_for_the_answer();
        update(app, Message::Frame);
        times += 1;
        assert!(times < 5, "begun again and again: {}", app.status);
    }
    assert!(times > 1, "it was made once, so nothing was asked of what was made");
}

/// What the ticket measured: a finer step let through by the guess came to
/// more than Save writes, with undo gone. It is asked again of what was made,
/// and lands on the finest that does fit.
#[test]
fn a_resample_that_comes_to_more_than_was_guessed_lands_within_the_ceiling() {
    let wanted = VOXEL_SIZE_MM / 2.0;
    let progress = hani_core::progress::Progress::default();
    let mut app = a_body_of_everything();
    let was = app.doc.voxel_size();
    let fine = app.doc.resampled(wanted, progress.whole()).expect("nobody stops it").charged();
    let guessed = (charged(&app) as f64 * f64::from(was / wanted).powi(2)) as u64;
    assert!(guessed < fine, "the guess, {guessed}, is not short of {fine}, so nothing is asked");

    let beside = app.pictures_held();
    assert!(beside > 0, "there is no picture to count");

    with_ceiling(&mut app, fine + beside - 1);
    update(&mut app, Message::Size(SizeMessage::Resample(wanted)));
    settle_long_work_begun_again(&mut app);
    let landed = app.doc.voxel_size();
    assert!(wanted < landed && landed < was, "landed on {landed}: {}", app.status);
    assert!(charged(&app) < fine, "{} bytes", charged(&app));
    assert!(app.room().already_past().is_none(), "Save refuses what the resample left");
    assert!(app.status.contains("the finest that fits"), "{}", app.status);
    assert!(app.status.contains(&format!("{wanted:.3} mm did not fit")), "{}", app.status);

    let mut app = a_body_of_everything();
    with_ceiling(&mut app, fine + beside);
    update(&mut app, Message::Size(SizeMessage::Resample(wanted)));
    settle_long_work(&mut app);
    assert_eq!(app.doc.voxel_size(), wanted, "refused at the ceiling to the byte: {}", app.status);
    assert_eq!(charged(&app), fine);
}

/// With nowhere finer to land the resample is refused, and the document, its
/// undo and its file's marker are as they were.
#[test]
fn a_resample_refused_as_it_lands_leaves_everything_as_it_was() {
    let mut app = a_body_of_everything();
    let before = kept(&app);
    update(&mut app, Message::Size(SizeMessage::Resample(before.voxel_mm / 2.0)));
    // Lowered while it was at work: the guess at the press was of another one.
    with_ceiling(&mut app, before.charged + before.charged / 50);
    settle_long_work(&mut app);

    assert!(app.status.starts_with("could not resample"), "{}", app.status);
    assert!(app.status.contains("ceiling"), "{}", app.status);
    assert_eq!(kept(&app), before);
    update(&mut app, Message::Undo);
    assert!(app.doc.active_volume().mask().is_free(), "the last entry was not undone");
}

/// What the ceiling leaves room for is asked of the mesh pool as well, at the
/// press and again once it is made, and the coarser of the two is gone to.
#[test]
fn a_resample_held_by_memory_is_held_by_the_mesh_pool_too() {
    let was = a_body_of_everything().doc.voxel_size();
    let wanted = was / 2.0;
    // Room for 1.2 times the vertices there are: 0.94 of the voxel size.
    let pool = hani_gpu::PoolStats {
        vertices_reserved: 1_000_000,
        indices_reserved: 1_000_000,
        vertex_capacity: 1_200_000,
        index_capacity: 2_000_000,
        ..Default::default()
    };
    for lowered_while_at_work in [false, true] {
        let mut app = a_body_of_everything();
        let room_for_more = charged(&app) * 2;
        if lowered_while_at_work {
            update(&mut app, Message::Size(SizeMessage::Resample(wanted)));
        }
        app.shared.set_stats_for_tests(pool);
        with_ceiling(&mut app, room_for_more);
        if lowered_while_at_work {
            settle_long_work_begun_again(&mut app);
        } else {
            update(&mut app, Message::Size(SizeMessage::Resample(wanted)));
            settle_long_work(&mut app);
        }
        let share = app.doc.voxel_size() / was;
        assert!((0.93..0.96).contains(&share), "landed on {share} of the size: {}", app.status);
    }
}

/// Someone who asked for a coarser voxel is not told which is the finest.
#[test]
fn a_coarser_voxel_refused_names_no_finest_size() {
    let app = a_body_of_everything();
    let was = app.doc.voxel_size();
    let words = |wanted| app.no_memory_for(wanted, 9e9, 1.5).0;
    assert!(words(was / 2.0).ends_with("is the finest that fits"), "{}", words(was / 2.0));
    assert!(words(was * 2.0).ends_with(" GB ceiling"), "{}", words(was * 2.0));
}

/// A document past the ceiling is not kept from being made smaller, though
/// what it comes to is past it still.
#[test]
fn a_document_past_the_ceiling_may_be_made_coarser() {
    let mut app = a_body_of_everything();
    let (was, before) = (app.doc.voxel_size(), charged(&app));
    with_ceiling(&mut app, 1 << 20);
    update(&mut app, Message::Size(SizeMessage::Resample(was * 2.0)));
    settle_long_work(&mut app);
    assert_eq!(app.doc.voxel_size(), was * 2.0, "{}", app.status);
    let now = charged(&app);
    assert!((1 << 20) < now && now < before, "{before} bytes, and {now} after");
}

/// A turn of the whole model moves its bricks and makes none, so what clears
/// history there can take no document past the ceiling, and it is not asked.
#[test]
fn a_turn_is_charged_what_it_was() {
    let mut app = a_body_of_everything();
    let before = charged_body(app.doc.active_volume());
    for from in hani_core::Facing::ALL {
        app.orient(hani_core::AxisRotation::taking(from, hani_core::Facing::Up));
        assert_eq!(charged_body(app.doc.active_volume()), before, "{from:?} turned up");
    }
}

/// A picture is refused as it is taken in where the ceiling has no room for
/// its file and its texels, and nothing is put up; one taken in where another
/// stands is asked only for what it holds more.
#[test]
fn a_picture_holds_to_the_ceiling_as_it_is_taken_in() {
    let (_, held) = a_picture(128, 5000);
    holds_to_the_byte(
        "a picture",
        a_body_of_everything(),
        held,
        |app| put_up(app, Plane::Front, a_picture(128, 5000).0),
        |app| app.references.on(Plane::Front).is_some(),
    );

    let mut app = a_body_of_everything();
    let (stands, held) = a_picture(128, 5000);
    put_up(&mut app, Plane::Front, stands);
    with_room_for(&mut app, 0);
    let before = app.charged();
    put_up(&mut app, Plane::Side, a_picture(8, 10).0);
    assert!(app.references.on(Plane::Side).is_none(), "put up past the ceiling");
    let ours = |app: &Hani| app.references.on(Plane::Front).map(|it| it.picture.len());
    put_up(&mut app, Plane::Front, a_picture(128, 5001).0);
    assert_eq!(ours(&app), Some(5000), "a byte more in its place was taken: {}", app.status);
    let (same, as_much) = a_picture(128, 5000);
    assert_eq!(as_much, held);
    put_up(&mut app, Plane::Front, same);
    assert!(app.status.contains("front plane"), "as much in its place: {}", app.status);
    assert_eq!(app.charged(), before);

    // Its file is the document's whether or not it is decoded.
    app.reference_view.decoded[Plane::Front.index()] = None;
    assert_eq!(before - app.charged(), held - 5000, "less than its texels");
}

/// Save and Open hold the bodies to the ceiling and not the pictures: a
/// sculpt whose pictures take it past is saved, opens with them, and only
/// then refuses what adds to it.
#[test]
fn a_document_its_pictures_take_past_the_ceiling_is_saved_and_opens() {
    let directory = hani_core::testing::Scratch::new("pictures-past-the-ceiling");
    let path = directory.join("with-pictures.hani");
    let mut app = with_ball(10.0);
    app.page = None;
    let mut file = Vec::new();
    image::DynamicImage::ImageRgba8(image::RgbaImage::new(64, 64))
        .write_to(&mut std::io::Cursor::new(&mut file), image::ImageFormat::Png)
        .expect("a png writes");
    let picture = crate::app::references::decode("front.png", &file).expect("it decodes");
    put_up(&mut app, Plane::Front, ("front.png".into(), Arc::from(file), Arc::new(picture)));
    let bodies = charged(&app);
    with_ceiling(&mut app, bodies);
    app.save_project(&path);
    assert!(!app.unsaved, "not saved: {}", app.status);

    let mut opened = app_of_its_own();
    opened.page = None;
    with_ceiling(&mut opened, bodies);
    opened.open_project(&path);
    assert!(opened.references.on(Plane::Front).is_some(), "the picture did not come back");
    assert_eq!(charged(&opened), bodies);
    press(&mut opened, centre_of_viewport());
    assert!(opened.status.contains("no stroke is taken"), "{}", opened.status);
    update(&mut opened, Message::Reference(ReferenceMessage::Remove));
    press(&mut opened, centre_of_viewport());
    assert!(!opened.status.contains("no stroke is taken"), "{}", opened.status);
}

/// What is asked of the ceiling now and was not before, the relief of a wash
/// and the pictures, takes nothing from an ordinary sculpt: a ball coated whole
/// on four layers, with metal and a wash among them, and masked, goes through
/// every door that adds, with no picture and with three as large as are taken,
/// under the least ceiling that can be set. The ball a document starts at, 30 mm,
/// was charged 42 MB plain, 346 so painted and 598 with the pictures (measured by
/// this test on it, 2026-12-30), of the 6442 a build ships with.
#[test]
fn an_ordinary_painted_sculpt_goes_through_every_door() {
    for pictures in [false, true] {
        let mut app = with_ball(12.0);
        app.page = None;
        with_ceiling(&mut app, crate::app::ceiling::bytes(crate::app::ceiling::FLOOR));
        update(&mut app, Message::BrushKindChanged(hani_core::BrushKind::Paint));
        for layer in 0..4 {
            if layer > 0 {
                update(&mut app, Message::Layers(LayersMessage::Added));
            }
            update(&mut app, Message::Painting(PaintingMessage::Colour([40 * layer, 0, 90])));
            update(&mut app, Message::Painting(PaintingMessage::Coated));
        }
        update(&mut app, Message::Layers(LayersMessage::Metal(1, true)));
        update(&mut app, Message::Layers(LayersMessage::Blended(3, Blend::Wash)));
        assert_eq!(app.doc.active_volume().layers().metas()[3].blend, Blend::Wash);
        update(&mut app, Message::Mask(MaskMessage::Generated(MaskGenerator::Smoothness)));
        if pictures {
            for plane in [Plane::Top, Plane::Front, Plane::Side] {
                put_up(&mut app, plane, a_picture(hani_gpu::MOST_PIXELS_ACROSS, 64 << 20).0);
                assert!(app.references.on(plane).is_some(), "{plane:?}: {}", app.status);
            }
        }

        update(&mut app, Message::Layers(LayersMessage::Added));
        assert_eq!(app.doc.active_volume().layers().len(), 5, "{}", app.status);
        let grown = [
            Message::Coats(crate::message::CoatsMessage::Spongechop),
            Message::Mask(MaskMessage::AmountChanged(1.0)),
            Message::Mask(MaskMessage::AmountReleased),
            Message::Outliner(OutlinerMessage::Duplicated),
        ];
        for message in grown {
            let before = app.charged();
            update(&mut app, message.clone());
            land_what_was_begun(&mut app);
            assert!(!app.status.contains("ceiling"), "{message:?}: {}", app.status);
            if !matches!(
                message,
                Message::Mask(MaskMessage::AmountChanged(_))
                    | Message::Mask(MaskMessage::AmountReleased)
            ) {
                assert!(app.charged() > before, "{message:?} added nothing: {}", app.status);
            }
        }
        app.arm_gizmo().expect("the gizmo is taken up");
        let largest = app.gizmo.take().expect("armed").max_scale;
        assert!(largest > 1.5, "the most it can be scaled is {largest}");
    }
}
