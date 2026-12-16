// SPDX-License-Identifier: AGPL-3.0-only

//! A varnish from the rack, driven as a user drives it: by messages and
//! pointer events. Issue 240: "Varnish selected and applied from the paint
//! rack seems to go on as white without affecting surface finish, it
//! doesn't show up as gloss".
//!
//! What it was: the paint index filed every varnish as the paint, primer,
//! wash, air or spray of its product line, by the white or grey its tables
//! give it, and the rack took one up as that: its colour into the brush and
//! a Normal layer under it. So it went on as white paint, and laid no
//! finish. Now a varnish is a kind of its own, laid on a Varnish layer as
//! its finish, by any touch.

use super::test_support::{SIZE, app, press, release, update};
use super::*;
use crate::message::{CoatsMessage, DesignerMessage, PaintTouch, RackMessage};
use crate::paint_index::{self, Kind};
use glam::IVec3;
use hani_core::paint::Finish;
use hani_core::paint::field::{BARE, Rgba};
use hani_core::paint::layers::Blend;
use iced::Vector;

const CENTRE: Vector = Vector { x: SIZE.x / 2.0, y: SIZE.y / 2.0 };

/// The application in Paint, a red coat on the ball, and AK's gloss
/// varnish put on the rack and taken up from it.
fn varnish_in_hand() -> Hani {
    let mut app = app();
    update(&mut app, Message::BrushKindChanged(hani_core::BrushKind::Paint));
    update(&mut app, Message::WorkspaceChosen(crate::message::Workspace::Paint));
    update(&mut app, Message::Painting(crate::message::PaintingMessage::Colour([170, 40, 35])));
    update(&mut app, Message::PaintTouchChosen(PaintTouch::Fill));
    press(&mut app, CENTRE);
    release(&mut app);
    assert!(!app.doc.active_volume().paint().is_empty(), "the red coat laid nothing");
    update(&mut app, Message::PaintTouchChosen(PaintTouch::Loaded));
    let gloss = paint_index::index()
        .iter()
        .position(|paint| paint.brand == "AKRC" && paint.name == "Gloss Varnish")
        .expect("AK's gloss varnish is in the index");
    update(&mut app, Message::Rack(RackMessage::Added(gloss)));
    let at = app.painting.rack.rack().paints.len() - 1;
    update(&mut app, Message::Rack(RackMessage::Picked(at)));
    app
}

/// Every voxel of the active layer with paint on it.
fn laid(app: &Hani) -> Vec<Rgba> {
    let volume = app.doc.active_volume();
    let mut out = Vec::new();
    for coord in volume.brick_coords() {
        let origin = coord.origin();
        for index in 0..32 * 32 * 32 {
            let cell = origin + IVec3::new(index % 32, (index / 32) % 32, index / 1024);
            let rgba = volume.paint().at(cell);
            if rgba != BARE {
                out.push(rgba);
            }
        }
    }
    out
}

/// What is seen of every painted voxel: its colour, and whether a gloss
/// coat is on it.
fn seen(app: &Hani) -> Vec<(IVec3, Rgba, f32)> {
    let volume = app.doc.active_volume();
    let mut out = Vec::new();
    for coord in volume.brick_coords() {
        let origin = coord.origin();
        for index in (0..32 * 32 * 32).step_by(7) {
            let cell = origin + IVec3::new(index % 32, (index / 32) % 32, index / 1024);
            let rgba = volume.display_paint().at(cell);
            if rgba != BARE {
                out.push((cell, rgba, volume.finish_at(cell).coat));
            }
        }
    }
    out
}

/// Taken up, a gloss varnish leaves the colour in hand, makes its layer a
/// Varnish layer, named plainly, and puts its finish in COATS; a stroke
/// across the model lays the gloss and no colour: what is seen is the red
/// it was, under a coat of gloss.
#[test]
fn a_varnish_from_the_rack_is_brushed_on_clear_and_glossy() {
    let mut app = varnish_in_hand();
    assert_eq!(app.painting.colour, [170, 40, 35], "a varnish took a colour into the brush");
    assert_eq!(app.painting.coats.varnish, Finish::Gloss);
    let layers = app.doc.active_volume().layers();
    let meta = layers.metas()[layers.active()].clone();
    assert_eq!((meta.blend, meta.metal, meta.name.as_str()), (Blend::Varnish, false, "Varnish"));
    let before = seen(&app);

    press(&mut app, CENTRE);
    for step in [20.0, 40.0, 20.0, 0.0] {
        app.on_pointer(crate::message::PointerEvent::Moved {
            position: Vector::new(CENTRE.x + step, CENTRE.y),
            size: SIZE,
        });
    }
    release(&mut app);
    let coat = laid(&app);
    assert!(coat.len() > 500, "the stroke laid {} voxels", coat.len());
    assert!(coat.iter().all(|rgba| rgba[..3] == [Finish::Gloss.code(), 0, 0]), "a colour was laid");
    app.remesh_dirty();
    let after = seen(&app);
    assert_eq!(
        before.iter().map(|(cell, rgba, _)| (*cell, *rgba)).collect::<Vec<_>>(),
        after.iter().map(|(cell, rgba, _)| (*cell, *rgba)).collect::<Vec<_>>(),
        "the varnish changed the colour seen"
    );
    let glossed = after.iter().filter(|(_, _, coat)| *coat > 0.5).count();
    assert!(glossed > 100, "only {glossed} voxels seen are under the gloss");
    let rough =
        app.doc.active_volume().finish_at(after.iter().find(|s| s.2 > 0.9).expect("a coat").0);
    assert!((rough.coat_roughness - Finish::Gloss.roughness_and_metal().0).abs() < 2.0 / 255.0);
}

/// Sprayed with the airbrush and poured with the fill, a varnish lays its
/// finish and no colour, as brushed.
#[test]
fn a_varnish_is_sprayed_and_poured_as_a_finish() {
    for touch in [PaintTouch::Airbrush, PaintTouch::Fill] {
        let mut app = varnish_in_hand();
        update(&mut app, Message::PaintTouchChosen(touch));
        let layers = app.doc.active_volume().layers();
        assert_eq!(layers.metas()[layers.active()].blend, Blend::Varnish, "{touch:?} left it");
        press(&mut app, CENTRE);
        if touch == PaintTouch::Airbrush {
            for _ in 0..10 {
                app.spray_for(0.016);
            }
        }
        release(&mut app);
        let coat = laid(&app);
        assert!(coat.len() > 50, "{touch:?} laid {} voxels", coat.len());
        assert!(
            coat.iter().all(|rgba| rgba[..3] == [Finish::Gloss.code(), 0, 0]),
            "{touch:?} laid a colour"
        );
    }
}

/// A paint of colour taken up after a varnish goes on a Normal layer of
/// its own over the varnish, and its colour is in the brush.
#[test]
fn a_paint_after_a_varnish_goes_on_a_layer_of_its_own() {
    let mut app = varnish_in_hand();
    press(&mut app, CENTRE);
    release(&mut app);
    update(&mut app, Message::Rack(RackMessage::Picked(2)));
    let layers = app.doc.active_volume().layers();
    let meta = layers.metas()[layers.active()].clone();
    assert_eq!(meta.blend, Blend::Normal);
    assert_eq!(app.painting.colour, app.painting.rack.rack().paints[2].rgb);
}

/// The designer opens a varnish as a Varnish, its finish chosen and its
/// colour's controls not there; a finish changed is kept on the rack and
/// read back from the rack's file; and every kind the engine knows is in
/// its list but a colour reference.
#[test]
fn the_designer_shows_a_varnish_as_a_varnish() {
    let offered = super::designer::kinds_offered();
    for kind in Kind::ALL {
        assert_eq!(offered.contains(&kind), kind != Kind::Reference, "{kind}");
    }
    let mut app = varnish_in_hand();
    let at = app.painting.rack.rack().paints.len() - 1;
    update(&mut app, Message::Designer(DesignerMessage::Edit(at)));
    let designer = app.painting.designer.as_ref().expect("open");
    assert_eq!((designer.kind, designer.finish), (Kind::Varnish, Finish::Gloss));
    drop(app.designer_card());
    update(&mut app, Message::Designer(DesignerMessage::Finish(Finish::Satin)));
    update(&mut app, Message::Designer(DesignerMessage::Save));
    let paint = app.painting.rack.rack().paints[at].clone();
    assert_eq!((paint.kind, paint.varnish()), (Kind::Varnish, Finish::Satin));
    assert_eq!(app.painting.coats.varnish, Finish::Satin, "the saved varnish was not taken up");
    let back = super::rack::Rack::from_text(&app.painting.rack.rack().to_text()).expect("reads");
    assert_eq!(back.paints[at], paint);

    // A paint of the user's own made a varnish takes the finish its name
    // says.
    update(&mut app, Message::Designer(DesignerMessage::New));
    update(&mut app, Message::Designer(DesignerMessage::Name("Matt coat".to_string())));
    update(&mut app, Message::Designer(DesignerMessage::Kind(Kind::Varnish)));
    assert_eq!(app.painting.designer.as_ref().expect("open").finish, Finish::Matte);
    drop(app.designer_card());
}

/// A rack kept before the index knew varnishes: an index varnish kept as
/// the white paint the index filed it as is read as that varnish, with its
/// finish, and written as one; one of the user's own named a varnish
/// stays what it was made as; and a varnish with no finish written takes
/// the one its name says.
#[test]
fn an_old_racks_varnish_reads_as_a_varnish() {
    let text = "name = Old\n\
                paint = paint\tE5E5E5\tAKRC\tGloss Varnish\n\
                paint = wash\tF0F0F0\tArmy_Painter\tAnti-Shine Matt Varnish\n\
                paint = paint\tE5E5E5\t\tGloss Varnish\n\
                paint = paint\tE5E5E5\tAKRC\tGloss Varnosh\n\
                paint = varnish\tFFFFFF\t\tMy Matt Varnish\n\
                paint = paint\tFFFFFF\tTamiya\tClear\n\
                paint = paint\tFFFFFF\tRevell\tClear\n";
    let rack = super::rack::Rack::from_text(text).expect("a rack");
    let kinds: Vec<(Kind, Finish)> =
        rack.paints.iter().map(|paint| (paint.kind, paint.varnish())).collect();
    assert_eq!(
        kinds,
        [
            (Kind::Varnish, Finish::Gloss),
            (Kind::Varnish, Finish::Matte),
            (Kind::Paint, Finish::Matte),
            (Kind::Paint, Finish::Matte),
            (Kind::Varnish, Finish::Matte),
            // Tamiya's three Clears are all gloss.
            (Kind::Varnish, Finish::Gloss),
            // Revell's two, one gloss and one matt, alike in brand, name and
            // colour: the finish its name gives, satin, and not the first
            // found (found in review: the matt one read as gloss).
            (Kind::Varnish, Finish::Satin),
        ]
    );
    let written = rack.to_text();
    assert!(written.contains("paint = varnish\tE5E5E5\tAKRC\tGloss Varnish\tgloss\n"), "{written}");
    assert_eq!(super::rack::Rack::from_text(&written), Some(rack));
}

/// The active layer's blend and name, and how many layers there are.
fn active_layer(app: &Hani) -> (Blend, String, usize) {
    let layers = app.doc.active_volume().layers();
    let meta = layers.metas()[layers.active()].clone();
    (meta.blend, meta.name, layers.len())
}

/// Found in review: a varnish taken up while erasing made a new empty
/// Varnish layer, and the eraser then worked on that and took nothing
/// off. Erasing, a varnish changes no layer, as any paint taken up does
/// not, and the eraser still takes paint off the layer it was on.
#[test]
fn a_varnish_taken_up_while_erasing_leaves_the_layer() {
    let mut app = varnish_in_hand();
    press(&mut app, CENTRE);
    release(&mut app);
    // Back on the red, erasing.
    update(&mut app, Message::Layers(crate::message::LayersMessage::Chosen(0)));
    let erase = crate::message::PaintingMessage::Mode(crate::message::PaintMode::Erase);
    update(&mut app, Message::Painting(erase));
    let before = active_layer(&app);
    let red: u32 = laid(&app).iter().map(|rgba| u32::from(rgba[3])).sum();
    let at = app.painting.rack.rack().paints.len() - 1;
    update(&mut app, Message::Rack(RackMessage::Picked(at)));
    assert_eq!(active_layer(&app), before, "a varnish taken up while erasing changed the layer");
    press(&mut app, CENTRE);
    release(&mut app);
    let left: u32 = laid(&app).iter().map(|rgba| u32::from(rgba[3])).sum();
    assert!(left < red, "nothing was erased: {left} of {red}");
}

/// Found in review: after a varnish, a colour chosen by its hex or a
/// swatch, by a channel, or by the eyedropper left the brush on the
/// Varnish layer, the colour in hand showing a colour and strokes laying
/// the varnish. Each road now leaves it for a Normal layer, as taking up a
/// paint of the rack does. A touch chosen keeps the varnish in hand (a
/// varnish is sprayed, sponged or poured as well as brushed), and what is
/// in hand says it is a varnish.
#[test]
fn a_colour_chosen_by_any_road_leaves_the_varnish() {
    use crate::message::PaintingMessage;
    type Road<'a> = (&'a str, &'a dyn Fn(&mut Hani));
    let roads: [Road; 3] = [
        ("the hex", &|app: &mut Hani| {
            update(app, Message::Painting(PaintingMessage::Colour([10, 120, 40])));
        }),
        ("a channel", &|app: &mut Hani| {
            update(app, Message::Painting(PaintingMessage::Channel(1, 200)));
        }),
        ("the eyedropper", &|app: &mut Hani| {
            update(app, Message::Painting(PaintingMessage::PickArmed));
            press(app, CENTRE);
            release(app);
        }),
    ];
    for (road, take) in roads {
        let mut app = varnish_in_hand();
        press(&mut app, CENTRE);
        release(&mut app);
        assert!(app.lays_a_finish());
        take(&mut app);
        let (blend, _, _) = active_layer(&app);
        assert_eq!(blend, Blend::Normal, "by {road} the brush stayed on the varnish");
        assert!(!app.lays_a_finish(), "by {road} what is in hand still says varnish");
        press(&mut app, CENTRE);
        release(&mut app);
        let paint = laid(&app);
        assert!(!paint.is_empty(), "by {road} a stroke laid nothing");
        assert!(
            paint.iter().all(|rgba| rgba[..3] == app.painting.colour),
            "by {road} a stroke laid another colour than the one in hand"
        );
    }
    // A touch keeps the varnish in hand, and says so.
    let mut app = varnish_in_hand();
    update(&mut app, Message::PaintTouchChosen(PaintTouch::Sponge));
    assert_eq!(active_layer(&app).0, Blend::Varnish);
    assert!(app.lays_a_finish());
    drop(app.library(crate::message::Workspace::Paint));
}

/// A second varnish taken up over the first goes on the same layer, which
/// is named plainly and not for the first.
#[test]
fn a_second_varnish_goes_on_the_plainly_named_layer() {
    let mut app = varnish_in_hand();
    press(&mut app, CENTRE);
    release(&mut app);
    let matte = paint_index::index()
        .iter()
        .position(|paint| paint.brand == "AKRC" && paint.name == "Flat Varnish")
        .expect("AK's flat varnish");
    update(&mut app, Message::Rack(RackMessage::Tried(matte)));
    let (blend, name, _) = active_layer(&app);
    assert_eq!((blend, name.as_str()), (Blend::Varnish, "Varnish"));
    assert_eq!(app.painting.coats.varnish, Finish::Matte);
}

/// Every layer's name, blend, and the paint on it.
fn every_layer(app: &Hani) -> Vec<(String, Blend, Vec<Rgba>)> {
    let volume = app.doc.active_volume();
    let coords: Vec<_> = volume.brick_coords().collect();
    volume
        .layer_stack()
        .into_iter()
        .map(|(meta, field)| {
            let mut paint = Vec::new();
            for coord in &coords {
                let origin = coord.origin();
                for index in 0..32 * 32 * 32 {
                    let cell = origin + IVec3::new(index % 32, (index / 32) % 32, index / 1024);
                    let rgba = field.at(cell);
                    if rgba != BARE {
                        paint.push(rgba);
                    }
                }
            }
            (meta.name, meta.blend, paint)
        })
        .collect()
}

/// A dab of the built-in Hazard stamp across the middle of the view.
fn stamp_hazard(app: &mut Hani) {
    use crate::message::{DecalMessage, DecalPick, PointerButton, PointerEvent};
    use hani_core::paint::decal::BuiltInPicture;
    update(app, Message::PaintTouchChosen(PaintTouch::Decal));
    update(app, Message::Decal(DecalMessage::Chosen(DecalPick::BuiltIn(BuiltInPicture::Hazard))));
    assert!(app.painting.decal.as_stamp, "the Hazard picture is a stamp");
    let pressed =
        PointerEvent::Pressed { button: PointerButton::Left, position: CENTRE, size: SIZE };
    update(app, Message::Pointer(pressed));
    let to = Vector { x: CENTRE.x + 40.0, y: CENTRE.y };
    update(app, Message::Pointer(PointerEvent::Moved { position: to, size: SIZE }));
    update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
}

/// Found in review: a gloss varnish taken up, then the Decal touch and
/// the Hazard stamp, laid 2,398 voxels of [3, 0, 0], the gloss's code, as
/// a near-black colour on a new layer "Decal: Hazard": the stamp took what
/// a stroke on the Varnish layer lays and laid it as paint. With the
/// varnish in hand a stamp now lays the finish in the stamp's shape on the
/// Varnish layer, a gloss stencil, and makes no layer; no code is laid as
/// a colour anywhere.
#[test]
fn a_stamp_with_a_varnish_in_hand_stamps_the_finish_on_its_layer() {
    let mut app = varnish_in_hand();
    let layers = every_layer(&app).len();
    stamp_hazard(&mut app);
    assert!(app.lays_a_finish(), "what is in hand no longer says varnish");
    let stack = every_layer(&app);
    assert_eq!(
        stack.len(),
        layers,
        "a layer was made: {:?}",
        stack.iter().map(|l| &l.0).collect::<Vec<_>>()
    );
    let (_, blend, paint) = stack.last().expect("the varnish's layer");
    assert_eq!(*blend, Blend::Varnish);
    assert!(!paint.is_empty(), "the stamp laid no finish");
    assert!(paint.iter().all(|rgba| rgba[..3] == [Finish::Gloss.code(), 0, 0]));
    for (name, blend, paint) in &stack {
        if *blend != Blend::Varnish {
            assert!(
                paint.iter().all(|rgba| rgba[..3] != [Finish::Gloss.code(), 0, 0]),
                "{name} holds the gloss's code as a colour"
            );
        }
    }
}

/// A paint of the rack taken up in the Decal touch, over the Varnish layer
/// a varnish left active: the stamp is that paint, on a decal layer of its
/// own, and no code is laid as a colour.
#[test]
fn a_stamp_after_a_paint_is_that_paint_on_a_decal_layer() {
    let mut app = varnish_in_hand();
    update(&mut app, Message::PaintTouchChosen(PaintTouch::Decal));
    let blue = paint_index::index()
        .iter()
        .position(|paint| paint.kind == Kind::Paint && paint.rgb[2] > 150 && paint.rgb[0] < 60)
        .expect("a blue paint");
    update(&mut app, Message::Rack(RackMessage::Added(blue)));
    let at = app.painting.rack.rack().paints.len() - 1;
    update(&mut app, Message::Rack(RackMessage::Picked(at)));
    let colour = app.painting.colour;
    assert!(!app.lays_a_finish(), "a paint in hand still says varnish");
    stamp_hazard(&mut app);
    let stack = every_layer(&app);
    let (name, blend, paint) = stack.last().expect("a layer");
    assert_eq!((name.as_str(), *blend), ("Decal: Hazard", Blend::Normal));
    assert!(!paint.is_empty() && paint.iter().all(|rgba| rgba[..3] == colour), "{name}");
    for (name, blend, paint) in &stack {
        if *blend != Blend::Varnish {
            assert!(paint.iter().all(|rgba| rgba[..3] != [Finish::Gloss.code(), 0, 0]), "{name}");
        }
    }
}

/// The eyedropper on a Varnish layer takes the colour seen, which a
/// varnish does not change, and never the finish's code.
#[test]
fn the_eyedropper_over_a_varnish_takes_the_colour_under_it() {
    let mut app = varnish_in_hand();
    press(&mut app, CENTRE);
    release(&mut app);
    update(&mut app, Message::Painting(crate::message::PaintingMessage::PickArmed));
    press(&mut app, CENTRE);
    release(&mut app);
    assert_eq!(app.painting.colour, [170, 40, 35]);
    assert_eq!(active_layer(&app).0, Blend::Normal);
}

/// Found in review: with the eraser on a paint layer, a matte varnish taken
/// up and then Paint chosen left the layer Normal and the strokes laid the
/// old red, while the status line said the varnish was in hand. A varnish
/// taken up while erasing is now in hand when Paint is chosen, as a colour
/// is: Paint makes a Varnish layer and a stroke lays the matte. And a
/// colour taken up while erasing on a Varnish layer goes on a paint layer
/// when Paint is chosen.
#[test]
fn a_varnish_taken_up_while_erasing_is_in_hand_for_paint() {
    use crate::message::{PaintMode, PaintingMessage};
    let mut app = varnish_in_hand();
    press(&mut app, CENTRE);
    release(&mut app);
    update(&mut app, Message::Layers(crate::message::LayersMessage::Chosen(0)));
    update(&mut app, Message::Painting(PaintingMessage::Mode(PaintMode::Erase)));
    let red = laid(&app);
    let matte = paint_index::index()
        .iter()
        .position(|paint| paint.brand == "AKRC" && paint.name == "Flat Varnish")
        .expect("AK's flat varnish");
    update(&mut app, Message::Rack(RackMessage::Tried(matte)));
    update(&mut app, Message::Painting(PaintingMessage::Mode(PaintMode::Paint)));
    let (blend, name, _) = active_layer(&app);
    assert_eq!((blend, name.as_str()), (Blend::Varnish, "Varnish"), "{}", app.status);
    assert!(app.lays_a_finish());
    assert_eq!(app.painting.coats.varnish, Finish::Matte);
    press(&mut app, CENTRE);
    release(&mut app);
    assert!(laid(&app).iter().all(|rgba| rgba[..3] == [Finish::Matte.code(), 0, 0]));
    update(&mut app, Message::Layers(crate::message::LayersMessage::Chosen(0)));
    assert_eq!(laid(&app), red, "a stroke laid on the red");

    // A colour, while erasing on a Varnish layer, then Paint.
    let top = app.doc.active_volume().layers().len() - 1;
    update(&mut app, Message::Layers(crate::message::LayersMessage::Chosen(top)));
    update(&mut app, Message::Painting(PaintingMessage::Mode(PaintMode::Erase)));
    update(&mut app, Message::Painting(PaintingMessage::Colour([10, 120, 40])));
    update(&mut app, Message::Painting(PaintingMessage::Mode(PaintMode::Paint)));
    assert_eq!(active_layer(&app).0, Blend::Normal, "the colour went on the varnish");
    assert!(!app.lays_a_finish());
}

/// A refused merge says why and writes no undo entry: a varnish merged down
/// onto the red it lies over.
#[test]
fn a_refused_merge_says_why_and_writes_no_undo() {
    let mut app = varnish_in_hand();
    press(&mut app, CENTRE);
    release(&mut app);
    let revision = app.history.revision();
    let len = app.doc.active_volume().layers().len();
    update(&mut app, Message::Layers(crate::message::LayersMessage::MergedDown(len - 1)));
    assert_eq!(app.history.revision(), revision, "a refused merge wrote an undo entry");
    assert_eq!(app.doc.active_volume().layers().len(), len);
    assert!(app.status.contains("varnish"), "{}", app.status);
}

/// Found in the third review: a varnish taken up made its Varnish layer,
/// an undo took the layer away and left the varnish in hand, and Paint then
/// made a new Varnish layer though the panel showed the colour. An undo and
/// a redo put the varnish in hand as any other change of the layers does:
/// after the undo the colour is in hand, and Paint leaves the red layer
/// be; after the redo the Varnish layer is back, with the varnish in hand.
#[test]
fn an_undo_and_a_redo_put_the_varnish_in_hand_right() {
    use crate::message::{PaintMode, PaintingMessage};
    let mut app = varnish_in_hand();
    assert_eq!(active_layer(&app).0, Blend::Varnish);
    assert!(app.painting.varnish);
    update(&mut app, Message::Undo);
    let (blend, _, len) = active_layer(&app);
    assert_eq!((blend, len), (Blend::Normal, 1), "the undo left the Varnish layer");
    assert!(!app.painting.varnish, "the undo left the varnish in hand");
    assert!(!app.lays_a_finish());
    update(&mut app, Message::Painting(PaintingMessage::Mode(PaintMode::Paint)));
    assert_eq!(active_layer(&app), (Blend::Normal, active_layer(&app).1, 1), "Paint made a layer");
    update(&mut app, Message::Redo);
    assert_eq!(active_layer(&app).0, Blend::Varnish, "the redo did not bring the layer back");
    assert!(app.painting.varnish, "the redo left the varnish out of hand");
    update(&mut app, Message::Painting(PaintingMessage::Mode(PaintMode::Paint)));
    let (blend, _, len) = active_layer(&app);
    assert_eq!((blend, len), (Blend::Varnish, 2));
    assert!(app.lays_a_finish());
}

/// A soft stroke of gloss over a matte varnish leaves matte or gloss in
/// every voxel and no satin between them: a finish is a category, and the
/// codes of matte and gloss, 1 and 3, are not mixed like a colour at the
/// edge of the brush (issue 434). A fill of satin poured on the gloss runs
/// over the gloss and not over the matte round it.
#[test]
fn a_soft_edge_of_gloss_over_matte_is_never_satin() {
    let mut app = varnish_in_hand();
    update(&mut app, Message::Coats(CoatsMessage::Varnish(Finish::Matte)));
    update(&mut app, Message::PaintTouchChosen(PaintTouch::Fill));
    press(&mut app, CENTRE);
    release(&mut app);
    let count = |app: &Hani, finish: Finish| {
        laid(app).iter().filter(|rgba| rgba[0] == finish.code()).count()
    };
    let matte = count(&app, Finish::Matte);
    assert!(matte > 500 && matte == laid(&app).len(), "the matte coat laid {matte}");

    update(&mut app, Message::Coats(CoatsMessage::Varnish(Finish::Gloss)));
    update(&mut app, Message::PaintTouchChosen(PaintTouch::Loaded));
    press(&mut app, CENTRE);
    for step in [20.0, 40.0, 20.0, 0.0] {
        app.on_pointer(crate::message::PointerEvent::Moved {
            position: Vector::new(CENTRE.x + step, CENTRE.y),
            size: SIZE,
        });
    }
    release(&mut app);
    let (matte, gloss) = (count(&app, Finish::Matte), count(&app, Finish::Gloss));
    assert_eq!(count(&app, Finish::Satin), 0, "the edge of the gloss read as satin");
    assert!(gloss > 100 && matte > 100, "{gloss} gloss and {matte} matte");
    assert_eq!(gloss + matte, laid(&app).len());

    update(&mut app, Message::Coats(CoatsMessage::Varnish(Finish::Satin)));
    update(&mut app, Message::PaintTouchChosen(PaintTouch::Fill));
    press(&mut app, CENTRE);
    release(&mut app);
    // A few voxels of gloss a layer under the surface, under matte at the
    // brush's edge, are not under the shell the fill runs over.
    let (left, kept) = (count(&app, Finish::Gloss), count(&app, Finish::Matte));
    assert!(left * 10 <= gloss, "the fill missed the gloss: {left} of {gloss} left");
    assert!(kept * 10 >= matte * 9, "the fill of satin ran over the matte: {kept} of {matte} left");
}
