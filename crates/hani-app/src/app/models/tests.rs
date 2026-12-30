// SPDX-License-Identifier: AGPL-3.0-only

use super::*;
use crate::app::read_room::{ROOMY, ReadRoom};
use hani_core::testing::{Scratch, same_field};
use proptest::prelude::*;

/// [`super::make`], left to finish.
fn make(
    bytes: &[u8],
    extension: &str,
    fineness: Fineness,
    room: ReadRoom,
) -> Result<Ready, NotReady> {
    let made = super::make(bytes, extension, fineness, room, Progress::default().whole());
    made.map(|made| made.expect("nobody stopped it"))
}

/// An OBJ of a gear: `teeth` teeth round a disc `thick` millimetres
/// thick, lying on the bed as a print would (OBJ is Z up). Watertight,
/// every face outward.
pub(crate) fn gear_obj(teeth: usize, inner: f32, outer: f32, thick: f32) -> String {
    let count = teeth * 4;
    let outline: Vec<(f32, f32)> = (0..count)
        .map(|at| {
            let angle = at as f32 / count as f32 * std::f32::consts::TAU;
            let radius = if (at / 2) % 2 == 0 { outer } else { inner };
            (radius * angle.cos(), radius * angle.sin())
        })
        .collect();
    let mut obj = String::new();
    // 1: the top's middle, 2: the bottom's, then each point top and bottom.
    obj.push_str(&format!("v 0 0 {thick}\nv 0 0 0\n"));
    for (x, y) in &outline {
        obj.push_str(&format!("v {x} {y} {thick}\nv {x} {y} 0\n"));
    }
    let top = |at: usize| 3 + 2 * (at % count);
    let bottom = |at: usize| 4 + 2 * (at % count);
    for at in 0..count {
        let next = at + 1;
        obj.push_str(&format!("f 1 {} {}\n", top(at), top(next)));
        obj.push_str(&format!("f 2 {} {}\n", bottom(next), bottom(at)));
        obj.push_str(&format!("f {} {} {}\n", bottom(at), bottom(next), top(next)));
        obj.push_str(&format!("f {} {} {}\n", bottom(at), top(next), top(at)));
    }
    obj
}

/// A small body: a ball, painted and masked a little.
fn painted_ball() -> Volume {
    let mut volume = Volume::new(0.5);
    volume.seed_sphere(Vec3::ZERO, 6.0);
    let cell = glam::IVec3::new(0, 0, 12);
    volume.mask_mut_unrecorded().write(cell, hani_core::PROTECTED);
    volume.edit_paint(cell, cell, |_, _, _, _| [200, 10, 10, 255]);
    assert!(!volume.paint().is_empty(), "the ball was not painted");
    volume
}

/// A body kept as a model is a `.hani` of its shape alone: read back, the
/// field is the body's to the bit, and there is no paint and no mask.
#[test]
fn a_body_is_kept_as_its_field_and_not_its_paint() {
    let ball = painted_ball();
    let bytes = exemplar_of_body(&ball, ROOMY.ceiling()).expect("written");
    let ready = make(&bytes, HANI, Fineness::Preview, ROOMY).expect("read");
    assert!(!ready.meshed);
    assert!(same_field(&ready.volume, &ball), "the field changed on the way");
    let cell = glam::IVec3::new(0, 0, 12);
    assert_eq!(ready.volume.mask().at(cell), 0, "the mask was kept");
    assert!(ready.volume.paint().is_empty(), "the paint was kept");
    // Made again from the same bytes, at any fineness, it is the same.
    let again = make(&bytes, HANI, Fineness::Voxel(0.123), ROOMY).expect("read");
    assert!(same_field(&again.volume, &ready.volume));
}

/// A name is the body's or the file's, made one the library can hold; one
/// that is a shape's that comes with the application, or another model's,
/// is given a number and not taken from it; the same bytes again are the
/// model they were.
#[test]
fn a_model_is_kept_under_a_name_of_its_own() {
    let mut library = Library::session();
    let gear = gear_obj(8, 4.0, 5.0, 2.0);
    let other = gear_obj(9, 4.0, 5.0, 2.0);
    let kept = keep_in(&mut library, "Spur gear", gear.as_bytes(), "obj").expect("kept");
    assert_eq!(kept.as_str(), "Spur gear");
    let second = keep_in(&mut library, "Spur gear", other.as_bytes(), "OBJ").expect("kept");
    assert_eq!(second.as_str(), "Spur gear 2", "another model's name was taken");
    let found = |name: MapName| library.find(library::Kind::Shape, name).map(|item| item.hash);
    assert_eq!(found(kept), Some(Hash::of(gear.as_bytes())), "the first lost its name");
    let again = keep_in(&mut library, "A gear by another name", gear.as_bytes(), "obj");
    assert_eq!(again, Ok(kept), "the same bytes were kept as another model");
    let ball = keep_in(&mut library, "ball", b"solid nothing", "stl").expect("kept");
    assert_eq!(ball.as_str(), "ball 2", "a shape's name that comes with it was taken");
    assert!(keep_in(&mut library, "Picture", b"x", "png").is_err(), "a picture was a model");
    let nameless = keep_in(&mut library, "!!", b"y", "stl").expect("kept");
    assert_eq!(nameless.as_str(), "Model");
}

/// A model over the limit is refused, saying how big it is and what the
/// limit is, which is a mesh's or a body's; one at the limit is kept. A
/// byte over is said in bytes, which in megabytes would read as the limit.
#[test]
fn a_model_over_the_limit_is_refused_with_its_size() {
    let mut library = Library::session();
    let over = vec![b'v'; MOST_MESH_BYTES as usize + 1];
    let why = keep_in(&mut library, "Huge", &over, "obj").expect_err("kept");
    assert_eq!(why, "Huge is 67,108,865 bytes, over the 67,108,864 bytes a model may be");
    assert!(library.labels(library::Kind::Shape).is_empty());
    let why = keep_file("Huge.stl", &over, ROOMY).expect_err("kept");
    assert!(why.starts_with("Huge is 67,108,865 bytes, over"), "{why}");
    assert!(too_big("At", MOST_MESH_BYTES, "3mf").is_none());
    // A body's field may be bigger: a figure at a fine voxel.
    assert!(too_big("Figure", MOST_MESH_BYTES + 1, "hani").is_none());
    assert_eq!(
        too_big("Figure", MOST_BYTES + 1, "HANI").as_deref(),
        Some("Figure is 268,435,457 bytes, over the 268,435,456 bytes a model may be")
    );
    // The picker refuses a file by the same limit, a body's or a mesh's by
    // what its name ends in, before it reads it.
    assert_eq!((READABLE.most)("Figure.HANI"), MOST_BYTES);
    assert_eq!((READABLE.most)("Figure.hani"), MOST_BYTES);
    assert_eq!((READABLE.most)("Huge.stl"), MOST_MESH_BYTES);
    assert_eq!((READABLE.most)("Huge"), MOST_MESH_BYTES);
}

/// A file is read through before it is kept: one that is not what it says
/// is refused, and one of a kind that cannot be a model too.
#[test]
fn a_file_that_is_not_a_model_is_refused() {
    let why = keep_file("broken.obj", b"this is not an obj", ROOMY).expect_err("kept");
    assert!(why.starts_with("broken.obj: "), "{why}");
    let why = keep_file("notes.txt", b"v 0 0 0", ROOMY).expect_err("kept");
    assert!(why.contains("not an OBJ, STL, 3MF"), "{why}");
    // A HaniSculpt file of two bodies is two models, and refused.
    let mut doc = hani_core::Document::from_volume(painted_ball());
    let second = doc.active_volume().shape_only();
    doc.insert_body(1, 0, "Second".to_string(), second);
    let mut bytes = Vec::new();
    hani_core::project::write(&mut bytes, &doc, &hani_core::project::ProjectState::default())
        .expect("written");
    let why = keep_file("pair.hani", &bytes, ROOMY).expect_err("kept");
    assert!(why.contains("2 bodies"), "{why}");
}

/// A mesh is made a field at the fineness asked for, the same each time:
/// coarse for the preview, as fine as asked to be set down, and what was
/// made thrown away and made again is what it was.
#[test]
fn a_mesh_is_made_ready_from_its_exemplar_alone() {
    let gear = gear_obj(10, 8.0, 10.0, 3.0);
    let preview = make(gear.as_bytes(), "obj", Fineness::Preview, ROOMY).expect("made");
    assert!(preview.meshed);
    // Ninety-six voxels across its longest side, give or take the band.
    assert!((preview.volume.voxel_size() - 20.0 / PREVIEW_ACROSS).abs() < 1.0e-4);
    let fine = make(gear.as_bytes(), "obj", Fineness::Voxel(0.1), ROOMY).expect("made");
    assert!((fine.volume.voxel_size() - 0.1).abs() < 1.0e-6);
    assert!(fine.volume.brick_count() > preview.volume.brick_count());
    // Lying on the bed in the file, it stands up the sculpt's Y as an
    // import does: thin along Y.
    let (low, high) = fine.extent;
    let size = high - low;
    assert!(size.y < size.x * 0.5 && size.y < size.z * 0.5, "{size}");
    let again = make(gear.as_bytes(), "obj", Fineness::Voxel(0.1), ROOMY).expect("made");
    assert!(same_field(&fine.volume, &again.volume), "made twice, it is two things");

    // Through the application's library and the cache.
    let name = keep("Ready gear made twice", gear.as_bytes(), "obj").expect("kept");
    let hash = Hash::of(gear.as_bytes());
    let first = ready(name, Fineness::Voxel(0.1), ROOMY).expect("made");
    assert!(is_made(hash, Some(Fineness::Voxel(0.1))));
    assert!(same_field(&first.volume, &fine.volume));
    forget_made();
    assert!(!is_made(hash, Some(Fineness::Voxel(0.1))));
    let after = ready(name, Fineness::Voxel(0.1), ROOMY).expect("made again");
    assert!(same_field(&after.volume, &first.volume), "made again, it is not what it was");
    // The exemplar is what went in, whatever has been made of it.
    let located = library::library().locate(library::Kind::Shape, name).expect("there");
    assert_eq!(&*located.at.bytes().expect("bytes"), gear.as_bytes());
}

/// What was made is let go oldest first past the bytes it may hold, but
/// for the newest.
#[test]
fn what_was_made_is_held_to_its_bytes() {
    assert_eq!(Made::default().most, MOST_MADE_BYTES);
    let key = |byte: u8| Key { hash: Hash::of(&[byte]), fineness: None };
    let ready = || {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::ZERO, 20.0);
        Arc::new(Ready::of(volume, false).expect("a surface"))
    };
    let bytes = ready().volume.stats().resident_bytes;
    assert!(bytes > 0);
    let mut held = Made { most: bytes * 3, ..Made::default() };
    for byte in 0..5 {
        held.put(key(byte), ready());
    }
    assert!(held.get(key(1), 0).is_none(), "the oldest was held past the limit");
    assert!(held.get(key(4), 0).is_some(), "the newest was let go");
    // Wanted again, the oldest is the newest, and the next is let go.
    assert!(held.get(key(2), 0).is_some());
    held.put(key(5), ready());
    assert!(held.get(key(3), 0).is_none() && held.get(key(2), 0).is_some());
    let total: usize = held.entries.iter().map(|(_, _, bytes)| bytes).sum();
    assert!(total <= bytes * 3);
    // One bigger than the limit is held all the same, alone.
    let mut small = Made { most: 1, ..Made::default() };
    small.put(key(9), ready());
    small.put(key(8), ready());
    assert_eq!(small.entries.len(), 1);
    assert!(small.get(key(8), 0).is_some());
}

/// A brush file's `model:` finds a shape that comes with the application
/// by its name in any capitals, a kept one exactly, and reads past the
/// hash a later stage writes after it.
#[test]
fn a_brush_file_names_a_model() {
    assert_eq!(Model::named("cylinder"), Some(Model::BuiltIn(Form::Cylinder)));
    assert_eq!(Model::named("Ring"), Some(Model::BuiltIn(Form::Torus)));
    let gear = MapName::new("Spur gear").expect("a name");
    assert_eq!(Model::named("Spur gear"), Some(Model::Kept(gear)));
    assert_eq!(
        Model::named(&format!("Spur gear @{}", Hash::of(b"gear").hex())),
        Some(Model::Kept(gear))
    );
    assert_eq!(Model::named("Spur/gear"), None, "a name tidied would be written back as another");
    assert_eq!(Model::named("  "), None);
    for model in simple_shapes().into_iter().chain([Model::Kept(gear)]) {
        assert_eq!(Model::named(model.label()), Some(model));
        assert_eq!(Model::of_kind(model.kind()), Some(model));
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    /// **An exemplar read back is the bytes that went in**, whatever they
    /// are and whatever it is called, held for the session and on disk,
    /// and again after the library is opened afresh.
    #[test]
    fn an_exemplar_read_back_is_the_bytes_that_went_in(
        bytes in prop::collection::vec(any::<u8>(), 0..4096),
        name in "[A-Za-z][A-Za-z0-9 _-]{0,30}",
        extension in prop::sample::select(vec!["hani", "obj", "stl", "3mf"]),
    ) {
        let scratch = Scratch::new("exemplar");
        let mut held = Library::session();
        let mut kept = Library::open(scratch.to_path_buf());
        for library in [&mut held, &mut kept] {
            let model = keep_in(library, &name, &bytes, extension).expect("kept");
            let located = library.locate(library::Kind::Shape, model).expect("found");
            prop_assert_eq!(located.hash, Hash::of(&bytes));
            prop_assert_eq!(&*located.at.bytes().expect("read"), &bytes[..]);
        }
        let opened = Library::open(scratch.to_path_buf());
        let labels = opened.labels(library::Kind::Shape);
        prop_assert_eq!(labels.len(), 1);
        let located = opened.locate(library::Kind::Shape, labels[0]).expect("found again");
        prop_assert_eq!(&*located.at.bytes().expect("read"), &bytes[..]);
    }
}

/// A mesh of a few hundred thousand triangles, a bumpy ball 40 mm across, as a
/// binary STL and as an OBJ, and how many triangles it has.
fn a_bumpy_ball() -> (Vec<u8>, String, usize) {
    let (rings, segments) = (390_usize, 390_usize);
    let point = |ring: usize, segment: usize| {
        let theta = ring as f32 / rings as f32 * std::f32::consts::PI;
        let phi = segment as f32 / segments as f32 * std::f32::consts::TAU;
        let bump = 1.0 + 0.04 * (theta * 23.0).sin() * (phi * 19.0).sin();
        Vec3::new(theta.sin() * phi.cos(), theta.sin() * phi.sin(), theta.cos()) * 20.0 * bump
    };
    let mut triangles: Vec<[Vec3; 3]> = Vec::new();
    for ring in 0..rings {
        for segment in 0..segments {
            let next = (segment + 1) % segments;
            let (a, b) = (point(ring, segment), point(ring, next));
            let (c, d) = (point(ring + 1, segment), point(ring + 1, next));
            if ring > 0 {
                triangles.push([a, c, b]);
            }
            if ring + 1 < rings {
                triangles.push([b, c, d]);
            }
        }
    }
    let mut stl = vec![0_u8; 80];
    stl.extend_from_slice(&(triangles.len() as u32).to_le_bytes());
    let mut obj = String::new();
    for [a, b, c] in &triangles {
        stl.extend_from_slice(&[0_u8; 12]);
        for corner in [a, b, c] {
            for value in corner.to_array() {
                stl.extend_from_slice(&value.to_le_bytes());
            }
            obj.push_str(&format!("v {} {} {}\n", corner.x, corner.y, corner.z));
        }
        stl.extend_from_slice(&[0_u8; 2]);
    }
    for at in 0..triangles.len() {
        obj.push_str(&format!("f {} {} {}\n", at * 3 + 1, at * 3 + 2, at * 3 + 3));
    }
    (stl, obj, triangles.len())
}

/// What a model costs to keep and to make ready, by its kind and size: a
/// measurement, run by hand in release, and what the limit is chosen
/// from (`docs/LIBRARY.md`, stage 5):
/// `cargo test --release -p hani-app -- --ignored --nocapture what_a_model_costs`.
#[test]
#[ignore = "a measurement, not a claim: run by hand, in release"]
fn what_a_model_costs() {
    let time = |what: &mut dyn FnMut()| {
        let started = web_time::Instant::now();
        what();
        started.elapsed().as_secs_f64() * 1000.0
    };
    // A body the size of a figure: a 75 mm figure of a few parts, at two
    // voxels a sculptor might hold one at.
    for voxel in [0.25_f32, 0.1] {
        let parts: Vec<Box<dyn hani_core::solid::Solid>> = vec![
            Box::new(hani_core::solid::Step {
                from: Vec3::new(0.0, 8.0, 0.0),
                to: Vec3::new(0.0, 45.0, 0.0),
                radius: 9.0,
            }),
            Box::new(hani_core::solid::Step {
                from: Vec3::new(-4.0, 8.0, 0.0),
                to: Vec3::new(-6.0, -30.0, 2.0),
                radius: 4.0,
            }),
            Box::new(hani_core::solid::Step {
                from: Vec3::new(4.0, 8.0, 0.0),
                to: Vec3::new(6.0, -30.0, -2.0),
                radius: 4.0,
            }),
            Box::new(hani_core::solid::Step {
                from: Vec3::new(-9.0, 40.0, 0.0),
                to: Vec3::new(-22.0, 18.0, 6.0),
                radius: 3.0,
            }),
            Box::new(hani_core::solid::Step {
                from: Vec3::new(9.0, 40.0, 0.0),
                to: Vec3::new(20.0, 22.0, -8.0),
                radius: 3.0,
            }),
            Box::new(hani_core::solid::Step {
                from: Vec3::new(0.0, 52.0, 0.0),
                to: Vec3::new(0.0, 53.0, 0.0),
                radius: 7.0,
            }),
        ];
        let solids: Vec<&dyn hani_core::solid::Solid> =
            parts.iter().map(|part| part.as_ref()).collect();
        let body = hani_core::solid::body(voxel, &solids);
        let stats = body.stats();
        let mut bytes = Vec::new();
        let write =
            time(&mut || bytes = exemplar_of_body(&body, ROOMY.ceiling()).expect("written"));
        let mut made = None;
        let read =
            time(&mut || made = Some(make(&bytes, HANI, Fineness::Preview, ROOMY).expect("read")));
        let hash = time(&mut || assert_ne!(Hash::of(&bytes), Hash::of(b"")));
        eprintln!(
            "figure at {voxel} mm: {} dense bricks, {:.1} MB in memory; exemplar {:.1} MB, \
             written in {write:.0} ms, read in {read:.0} ms, hashed in {hash:.0} ms",
            stats.dense_bricks,
            stats.resident_bytes as f64 / 1048576.0,
            bytes.len() as f64 / 1048576.0,
        );
    }
    let (stl, obj, triangles) = a_bumpy_ball();
    for (kind, bytes) in [("stl", stl.as_slice()), ("obj", obj.as_bytes())] {
        let parse = time(&mut || {
            let read = hani_core::import::read_named(Path::new(&format!("bumpy.{kind}")), bytes);
            assert!(read.is_ok());
        });
        let mut checked = Ok(MapName::new("x").expect("a name"));
        let check = time(&mut || checked = keep_file(&format!("Bumpy.{kind}"), bytes, ROOMY));
        checked.expect("kept");
        let preview =
            time(&mut || drop(make(bytes, kind, Fineness::Preview, ROOMY).expect("made")));
        for voxel in [0.25_f32, 0.1] {
            let mut made = None;
            let set_down = time(&mut || {
                made = Some(make(bytes, kind, Fineness::Voxel(voxel), ROOMY).expect("made"))
            });
            let made = made.expect("made");
            eprintln!(
                "{} triangles as {kind}: {:.1} MB; parsed in {parse:.0} ms, read through to be \
                 kept in {check:.0} ms, made for the drag in {preview:.0} ms, made at {voxel} mm \
                 in {set_down:.0} ms ({:.1} MB in memory)",
                triangles,
                bytes.len() as f64 / 1048576.0,
                made.volume.stats().resident_bytes as f64 / 1048576.0,
            );
        }
    }
}

/// How long the window's thread is held by a model of 303,420 triangles, from
/// taking it in hand to its being set down, beside how long a person waits for
/// it: a measurement, run by hand in release and by itself:
/// `cargo test --release -p hani-app -- --ignored --nocapture what_a_model_holds`.
#[test]
#[ignore = "a measurement, not a claim: run by hand, in release"]
fn what_a_model_holds() {
    use crate::app::adding::Insert;
    use crate::app::test_support::{SIZE, answers_of, app_of_its_own, centre_of_viewport, press};
    use crate::message::{AddMessage, Message, PointerButton, PointerEvent};
    let (stl, _, _) = a_bumpy_ball();
    let name = keep_file("Bumpy held.stl", &stl, ROOMY).expect("kept");
    let millis = |since: web_time::Instant| since.elapsed().as_secs_f64() * 1000.0;
    for (separate, pixels) in [(true, 160.0), (true, 350.0), (false, 160.0), (false, 350.0)] {
        forget_made();
        let mut app = app_of_its_own();
        app.welcome = false;
        app.makings.beside = true;
        drop(app.update(Message::Add(AddMessage::SeparateToggled(separate))));
        let started = web_time::Instant::now();
        let task = app.update(Message::Add(AddMessage::Chosen(Some(Insert::Model(name)))));
        let taken = millis(started);
        for answer in answers_of(task) {
            if let iced_runtime::Action::Output(message) = answer {
                drop(app.update(message));
            }
        }
        let ready = millis(started);
        assert!(app.inserts.lent.is_some(), "{}", app.status);
        press(&mut app, centre_of_viewport());
        let position = centre_of_viewport() + iced::Vector::new(pixels, 0.0);
        drop(app.update(Message::Pointer(PointerEvent::Moved { position, size: SIZE })));
        drop(app.update(Message::Frame));
        let bodies = app.doc.body_count();
        let started = web_time::Instant::now();
        let released = PointerEvent::Released { button: PointerButton::Left };
        drop(app.update(Message::Pointer(released)));
        let release = millis(started);
        let mut frame = 0.0_f64;
        while app.long_work.is_running() {
            let one = web_time::Instant::now();
            drop(app.update(Message::Frame));
            frame = frame.max(millis(one));
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        let down = millis(started);
        assert_eq!(app.doc.body_count(), bodies + 1, "{}", app.status);
        let made = app.doc.nodes().last().and_then(hani_core::Node::volume).expect("a body");
        let (low, high) = made.surface_bounds().expect("a surface");
        eprintln!(
            "{}, {:.0} mm across, {:.1} MB: taken in hand, the window held {taken:.0} ms, ready \
             after {ready:.0} ms; let go, held {release:.0} ms, the longest frame after it \
             {frame:.0} ms, down after {down:.0} ms",
            if separate { "a body of its own" } else { "placed" },
            (high - low).max_element(),
            made.stats().resident_bytes as f64 / 1048576.0,
        );
    }
}

/// A body kept as a model is read under the application's memory ceiling
/// (issue 557): made at the shipped ceiling, then asked for at one under
/// what it is charged, it is refused with both numbers, and what was made
/// at the higher ceiling is not handed back for the lower.
#[test]
fn a_model_past_the_ceiling_is_refused_with_both_numbers() {
    let bytes = exemplar_of_body(&painted_ball(), ROOMY.ceiling()).expect("written");
    let name = keep("Ball over the ceiling", &bytes, HANI).expect("kept");
    ready(name, Fineness::Preview, ROOMY).expect("made under the shipped ceiling");
    let Err(why) = ready(name, Fineness::Preview, ReadRoom::under(1)) else {
        panic!("made over its ceiling")
    };
    assert!(
        why.starts_with("its bodies and masks come to about ")
            && why.ends_with(" GB memory ceiling; raise the memory ceiling in Preferences"),
        "{why}"
    );
    // One copy is kept whatever ceilings it is read under: at the byte it is
    // charged it is handed back, and one under that it is not.
    let hash = Hash::of(&bytes);
    let doc =
        hani_core::project::read_under(&mut &bytes[..], None, ROOMY.ceiling()).expect("read").0;
    let charged = hani_core::project::charged(&doc);
    let held = times_made(hash);
    for ceiling in [charged, charged + 1, ROOMY.ceiling() - 1] {
        ready(name, Fineness::Preview, ReadRoom::under(ceiling)).expect("the ceiling holds it");
    }
    assert_eq!(times_made(hash), held, "it was read again under another ceiling");
    assert!(ready(name, Fineness::Preview, ReadRoom::under(charged - 1)).is_err());
    let why = keep_file("Ball over the ceiling.hani", &bytes, ReadRoom::under(1))
        .expect_err("kept over it");
    assert!(why.contains(" GB memory ceiling"), "{why}");
}
