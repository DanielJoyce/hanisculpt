// SPDX-License-Identifier: AGPL-3.0-only

//! What the common operations spend on what the engine does for all of them
//! (issue 667, step 1): thirty-five operations on one large model, through the
//! application's own messages and pointer events, as two tables.
//!
//! **Counts first, and times apart.** The counts come from the engine's doors
//! (`hani_core::testing::tally`), and what they are held against does not:
//! the voxels that changed are found by reading the bodies before and after
//! each message ([`Kept`]), and the bricks drawn differently by the bytes of
//! the meshes the application made for the renderer. The same operations are
//! then played again with nothing counted and nothing compared, for the
//! times. How to run it is in `docs/PERFORMANCE.md`.
//!
//! A third table is of the strokes made while a long work runs beside the
//! window (`app/long_work.rs`): times alone, since how much of the work falls
//! under them is the machine's to say.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::Vector;

use hani_core::combine::BoolOp;
use hani_core::deform::DeformKind;
use hani_core::solid::{BuiltInMap, Form};
use hani_core::testing::{Changed, Kept, digest_of, mesh_bytes, tally};
use hani_core::{BrickCoord, NodeId, PrimitiveKind};
use hani_gpu::testing::TestDevice;
use hani_gpu::{SculptRenderer, SlotKey};

use super::adding::Insert;
use super::cut_tests::take_up_part_with_a_line;
use super::maps::MapOf;
use super::ring_cut::tests::set_proposal;
use super::test_support::*;
use super::*;
use crate::message::{
    AddMessage, DeformMessage, FormMessage, HollowMessage, PaintTouch, PaintingMessage,
    PointerButton, PointerEvent, RevolveMessage, RingMessage, SketchMessage, SmoothBodyMessage,
};
use crate::sketch::Shape;

/// The voxel of the large model: a quarter of the one the application opens
/// with, as in `what_a_stroke_costs`.
const FINE: f32 = VOXEL_SIZE_MM / 4.0;

/// The bodies as they were after the last message, and every mesh as it was
/// last drawn.
#[derive(Default)]
struct Before {
    bodies: HashMap<NodeId, Kept>,
    drawn: HashMap<(NodeId, BrickCoord), u64>,
}

impl Before {
    fn of(app: &Hani) -> Self {
        let mut before = Before::default();
        before.changes(app);
        before.drawn_differently(app);
        before
    }

    /// The voxels changed since this was last asked, over every body and
    /// every boolean group's shown result, which is a field of its own. One
    /// that has left the document is not counted: nothing of it was written.
    fn changes(&mut self, app: &Hani) -> Changed {
        let mut changed = Changed::default();
        let shown = |id| app.doc.volume(id).or_else(|| app.doc.boolean_result(id));
        let ids = app.doc.nodes().iter().map(|node| node.id);
        for (id, volume) in ids.filter_map(|id| Some((id, shown(id)?))) {
            let kept = self.bodies.entry(id).or_insert_with(|| Kept::nothing(volume.voxel_size()));
            changed.add(kept.changes(volume));
        }
        self.bodies.retain(|id, _| shown(*id).is_some());
        changed
    }

    /// What was meshed since this was last asked, held to what was drawn. A
    /// body that has left the document is no longer drawn after it.
    fn drawn_differently(&mut self, app: &Hani) -> Redrawn {
        let mut redrawn = Redrawn::default();
        let mut were: HashMap<BrickCoord, Vec<u64>> = HashMap::new();
        for ((_, coord), digest) in &self.drawn {
            were.entry(*coord).or_default().push(*digest);
        }
        app.shared.drain_queue_for_tests(|SlotKey { body, coord }, with| {
            let now = match with {
                Ok(mesh) => {
                    redrawn.meshed += 1;
                    (!mesh.is_empty()).then(|| digest_of(&mesh_bytes(mesh)))
                }
                Err(row) => {
                    redrawn.handed_on += 1;
                    self.drawn.get(&(row, coord)).copied()
                }
            };
            let was = match now {
                Some(digest) => self.drawn.insert((body, coord), digest),
                None => self.drawn.remove(&(body, coord)),
            };
            redrawn.differently += u64::from(was != now);
            redrawn.by_none += u64::from(
                now.is_some_and(|now| !were.get(&coord).is_some_and(|were| were.contains(&now))),
            );
        });
        self.drawn.retain(|(body, _), _| app.doc.node(*body).is_some());
        redrawn
    }

    /// The bricks still drawn as they were before an edit that changed them:
    /// every body meshed again whole, and those of its meshes that are not
    /// the ones last drawn. Nought, or an edit marked too little. Marked a
    /// box at a time and not by `Volume::mark_where_it_was`, which is one of
    /// the marks this holds.
    fn left_as_it_was(&mut self, app: &mut Hani) -> u64 {
        for (body, coord) in self.drawn.keys() {
            if let Some(volume) = app.doc.volume_mut(*body) {
                volume.mark_dirty_voxel_range(coord.origin(), coord.max_voxel());
            }
        }
        meshed_whole(app);
        self.drawn_differently(app).differently
    }
}

/// The bricks one message meshed.
#[derive(Default)]
struct Redrawn {
    meshed: u64,
    /// Drawn with the mesh a row of a folder has, in place of being meshed.
    handed_on: u64,
    /// Whose mesh is not the one the same body had there.
    differently: u64,
    /// Whose mesh is one that no body had there: the least a message has to
    /// mesh when what a body is made into keeps the meshes it had.
    by_none: u64,
}

/// Every brick of every body meshed again.
fn meshed_whole(app: &mut Hani) {
    let ids: Vec<NodeId> = app.doc.nodes().iter().map(|node| node.id).collect();
    for id in ids {
        if let Some(volume) = app.doc.volume_mut(id) {
            volume.mark_everything_dirty();
        }
    }
    app.remesh_dirty();
}

/// What an operation came to: its counts when it was played to be counted,
/// its times when it was played to be timed.
#[derive(Default)]
struct Spending {
    /// The document as it was before the first message.
    model: hani_core::VolumeStats,
    messages: u32,
    copied_bytes: u64,
    visited: [u64; 3],
    marked: u64,
    changed: Changed,
    meshed: u64,
    handed_on: u64,
    drawn_differently: u64,
    drawn_by_none: u64,
    file_bytes: u64,
    whole: Duration,
    parts: tally::Spent,
    longest: Duration,
    /// Which message was the longest, and what it spent.
    longest_was: String,
    longest_parts: tally::Spent,
    uploaded: Uploaded,
    /// Each frame of [`Meter::lays`] that laid stamps, by itself.
    each: Vec<Stamped>,
}

/// What one frame of a stroke did that laid stamps.
struct Stamped {
    stamps: u32,
    took: Duration,
    parts: tally::Spent,
    visited: u64,
    /// Voxels, and the bricks they are in.
    changed: (u64, u64),
    copied_bytes: u64,
    marked: u64,
    differently: u64,
}

/// What putting the meshes in the renderer's buffers came to.
#[derive(Default)]
struct Uploaded {
    /// Packing them and sending them, on this thread.
    on_the_thread: Duration,
    /// From the first write until the card had them all.
    until_done: Duration,
    /// The most a message's meshes took on this thread.
    longest: Duration,
    blocks: u64,
    with_a_surface: u64,
    /// Drawn with what the card has already.
    handed_on: u64,
    /// The most blocks one message meshed.
    most: u64,
    bytes: u64,
}

/// A renderer on this machine's graphics card, which has the whole model
/// before an operation is timed, as the window's has.
struct Card {
    // Before the device, to be dropped first (`TestDevice`).
    renderer: SculptRenderer,
    device: TestDevice,
}

impl Card {
    fn new() -> Option<Self> {
        let device = hani_gpu::testing::device_or_skip("upload column of the profile")?;
        let renderer = SculptRenderer::new(
            device.device(),
            device.queue(),
            wgpu::TextureFormat::Bgra8UnormSrgb,
        );
        Some(Card { renderer, device })
    }

    /// Every mesh the application has made since this was last asked, put
    /// where the renderer draws it from by the door the viewport uses, after
    /// the bodies that have left, as `SharedFrame::apply` has it.
    fn takes(&mut self, app: &Hani) -> Uploaded {
        let (device, queue) = (self.device.device(), self.device.queue());
        if app.shared.take_pool_reset_for_tests() {
            self.renderer.reset_pool();
        }
        let mut gone = app.shared.take_forgotten_for_tests();
        gone.extend(app.shared.take_released_for_tests());
        for body in gone {
            self.renderer.forget_body(body);
        }
        let mut uploaded = Uploaded::default();
        let began = Instant::now();
        app.shared.drain_queue_for_tests(|key, with| {
            let mesh = match with {
                Ok(mesh) => mesh,
                Err(body) => {
                    self.renderer.hand_on_brick(SlotKey { body, ..key }, key);
                    uploaded.handed_on += 1;
                    return;
                }
            };
            self.renderer.upload_brick(device, queue, key, mesh);
            uploaded.blocks += 1;
            uploaded.with_a_surface += u64::from(!mesh.is_empty());
            uploaded.bytes += (mesh.vertices.len() * 36 + mesh.indices.len() * 4) as u64;
        });
        if uploaded.blocks == 0 {
            // What was handed on is a line in a table each.
            uploaded.on_the_thread = began.elapsed();
            return uploaded;
        }
        self.renderer.send_uploads();
        queue.submit([]);
        uploaded.on_the_thread = began.elapsed();
        device.poll(wgpu::PollType::wait_indefinitely()).expect("the device answers");
        uploaded.until_done = began.elapsed();
        uploaded.longest = uploaded.on_the_thread;
        uploaded.most = uploaded.blocks;
        uploaded
    }
}

/// Sends an operation's messages and reads what each one did.
struct Meter {
    /// Kept when the operation is counted, and `None` when it is timed.
    before: Option<Before>,
    /// Where the meshes go when the operation is timed, on a machine with a
    /// graphics card.
    card: Option<Card>,
    spending: Spending,
}

impl Meter {
    /// Ready to count what is done to `app` from here on. Only an instrument
    /// that is run alone turns the engine's own counters on
    /// ([`tally::count_everywhere`]); without them what is read off the bodies
    /// and the meshes is still so.
    fn counting(app: &Hani) -> Self {
        let before = Some(Before::of(app));
        tally::taken();
        Meter { before, card: None, spending: Spending::default() }
    }

    fn timing(app: &Hani) -> Self {
        app.shared.drain_pending_for_tests(|_, _, _| {});
        tally::spent();
        Meter { before: None, card: None, spending: Spending::default() }
    }

    /// [`Meter::timing`], with the meshes put on the graphics card besides.
    /// That is outside the clock of the messages, as it is in the
    /// application, where the viewport's `prepare` does it.
    fn timing_with_uploads(app: &mut Hani) -> Self {
        let mut card = Card::new();
        meshed_whole(app);
        if let Some(card) = &mut card {
            card.takes(app);
        }
        Meter { card, ..Meter::timing(app) }
    }

    fn say(&mut self, app: &mut Hani, message: Message) {
        let what = format!("{message:?}");
        self.does(app, &what, |app| update(app, message));
    }

    /// Work that is not a message of the application's: the writer's thread or
    /// a long work's, waited for. It is in the whole and is nobody's longest
    /// message; what it visited is counted, and its time is in no part, the
    /// parts being those of the window's own thread.
    fn waits(&mut self, app: &mut Hani, work: impl FnOnce(&mut Hani)) {
        let began = Instant::now();
        work(app);
        self.spending.whole += began.elapsed();
        self.reads(app);
    }

    /// What a press began beside the window (`app/long_work.rs`), waited for,
    /// and the frame that puts it in place.
    fn lands(&mut self, app: &mut Hani) {
        assert!(app.long_work.is_running(), "nothing was begun: {}", app.status);
        self.waits(app, |app| app.long_work.wait_for_the_answer());
        self.say(app, Message::Frame);
        assert!(!app.long_work.is_running(), "it waits: {}", app.status);
    }

    fn does(&mut self, app: &mut Hani, what: &str, work: impl FnOnce(&mut Hani)) {
        tally::spent();
        let began = Instant::now();
        work(app);
        let took = began.elapsed();
        let parts = tally::spent();
        let spending = &mut self.spending;
        spending.messages += 1;
        spending.whole += took;
        spending.parts += parts;
        if took > spending.longest {
            spending.longest = took;
            spending.longest_was = what.chars().take(40).collect();
            spending.longest_parts = parts;
        }
        self.reads(app);
    }

    fn reads(&mut self, app: &Hani) {
        if let Some(card) = &mut self.card {
            let took = card.takes(app);
            let all = &mut self.spending.uploaded;
            all.on_the_thread += took.on_the_thread;
            all.until_done += took.until_done;
            all.longest = all.longest.max(took.longest);
            all.blocks += took.blocks;
            all.with_a_surface += took.with_a_surface;
            all.handed_on += took.handed_on;
            all.most = all.most.max(took.most);
            all.bytes += took.bytes;
            return;
        }
        let Some(before) = &mut self.before else {
            app.shared.drain_pending_for_tests(|_, _, _| {});
            return;
        };
        let counted = tally::taken();
        let spending = &mut self.spending;
        spending.copied_bytes += counted.copied_bytes;
        spending.marked += counted.marked;
        for (all, grid) in spending.visited.iter_mut().zip([
            tally::Grid::Field,
            tally::Grid::Mask,
            tally::Grid::Paint,
        ]) {
            *all += counted.visited_in(grid);
        }
        spending.changed.add(before.changes(app));
        let redrawn = before.drawn_differently(app);
        spending.meshed += redrawn.meshed;
        spending.handed_on += redrawn.handed_on;
        spending.drawn_differently += redrawn.differently;
        spending.drawn_by_none += redrawn.by_none;
    }

    /// A drag of the left button through `points`, a frame after every move,
    /// and what the application still owes after the release.
    fn drags(&mut self, app: &mut Hani, points: &[Vector]) {
        let size = SIZE;
        self.say(app, Message::Pointer(PointerEvent::Moved { position: points[0], size }));
        self.say(
            app,
            Message::Pointer(PointerEvent::Pressed {
                button: PointerButton::Left,
                position: points[0],
                size,
            }),
        );
        for position in &points[1..] {
            self.say(app, Message::Pointer(PointerEvent::Moved { position: *position, size }));
            self.say(app, Message::Frame);
        }
        self.say(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
        self.say(app, Message::Frame);
        while app.rows_owed() {
            self.say(app, Message::Frame);
        }
    }
}

impl Meter {
    /// A drag as [`Meter::drags`] makes it, with a move and its frame taken as
    /// one, and what each that laid stamps came to kept by itself.
    fn lays(&mut self, app: &mut Hani, points: &[Vector]) {
        let size = SIZE;
        let button = PointerButton::Left;
        update(app, Message::Pointer(PointerEvent::Moved { position: points[0], size }));
        update(app, Message::Frame);
        self.reads(app);
        self.lays_one(app, PointerEvent::Pressed { button, position: points[0], size });
        for position in &points[1..] {
            self.lays_one(app, PointerEvent::Moved { position: *position, size });
        }
        update(app, Message::Pointer(PointerEvent::Released { button }));
        update(app, Message::Frame);
        while app.rows_owed() {
            update(app, Message::Frame);
        }
    }

    fn lays_one(&mut self, app: &mut Hani, event: PointerEvent) {
        let had = std::mem::take(&mut self.spending);
        self.does(app, "a stamp", |app| {
            update(app, Message::Pointer(event));
            update(app, Message::Frame);
        });
        let one = std::mem::replace(&mut self.spending, had);
        // A Move is dragged and not stamped, and its press only locks.
        let stamps = app.phases.last().stamps;
        if stamps > 0 {
            self.spending.each.push(Stamped {
                stamps,
                took: one.whole,
                parts: one.parts,
                visited: one.visited.iter().sum(),
                changed: (one.changed.all_voxels(), one.changed.bricks),
                copied_bytes: one.copied_bytes,
                marked: one.marked,
                differently: one.drawn_differently,
            });
        }
    }
}

/// The large model, or a smaller one of `voxel`: the starting ball painted
/// all over, with the half of it on the left of the view masked when
/// `masked`, the mask's edge eight voxels wide.
///
/// Both by the volume's own doors, as `feather_a_mask` of `app/replay.rs` lays
/// its mask. The Fill touch reaches as many voxels as its limit allows, which
/// is not the whole of this ball, and lays one colour, so that paint carried
/// to where it already was would look like paint left alone.
///
/// Within a stroke, as every brush lays both: it is the end of a stroke that
/// folds a mask brick of one value away, and a mask laid outside one stays
/// 32 KB in every brick of the body, which no body in the application is.
fn model(voxel: f32, masked: bool) -> Hani {
    let mut app = app();
    if voxel != VOXEL_SIZE_MM {
        resampled_to(&mut app, voxel);
    }
    app.viewport_size = Vec2::new(SIZE.x, SIZE.y);
    let across = |app: &Hani, x: f32| {
        app.surface_under(Vec2::new(SIZE.x / 2.0 + x, SIZE.y / 2.0)).expect("the ball is there")
    };
    let right = (across(&app, 100.0) - across(&app, -100.0)).normalize();
    let volume = app.doc.active_volume_mut();
    let coords: Vec<_> = volume.brick_coords().collect();
    volume.begin_stroke();
    for coord in &coords {
        volume.edit_paint(coord.origin(), coord.max_voxel(), |cell, _, _, _| {
            // A level every eight voxels, back and forth along each axis: a
            // file keeps runs of one colour, and a colour a voxel has none.
            let level =
                |along: i32| (along.div_euclid(8).rem_euclid(510) - 255).unsigned_abs() as u8;
            [level(cell.x), level(cell.y), level(cell.z), u8::MAX]
        });
    }
    for coord in coords.iter().filter(|_| masked) {
        volume.edit_mask(coord.origin(), coord.max_voxel(), |cell, _, _| {
            ((0.5 - cell.as_vec3().dot(right) / 8.0).clamp(0.0, 1.0) * f32::from(u8::MAX)) as u8
        });
    }
    volume.end_stroke();
    let laid = volume.stats();
    assert_eq!(laid.mask_dense_bricks > 0, masked, "{laid:?}");
    assert!(laid.mask_dense_bricks * 2 < laid.dense_bricks, "the mask was not folded: {laid:?}");
    app.remesh_dirty();
    update(&mut app, Message::PaintTouchChosen(PaintTouch::Loaded));
    update(&mut app, Message::BrushKindChanged(BrushKind::Draw));
    update(&mut app, Message::Frame);
    app
}

/// `count` moves `step` pixels apart, the first at `from`.
fn moves(from: (f32, f32), step: (f32, f32), count: usize) -> Vec<Vector> {
    (0..=count)
        .map(|at| at as f32)
        .map(|at| Vector::new(from.0 + step.0 * at, from.1 + step.1 * at))
        .collect()
}

/// Across the middle of the ball, from the masked half into the free one: 48
/// moves of 3 pixels.
fn across_the_edge() -> Vec<Vector> {
    moves((328.0, 300.0), (3.0, 0.0), 48)
}

fn round_the_middle() -> Vec<Vector> {
    (0..=64)
        .map(|step| std::f32::consts::TAU * step as f32 / 64.0)
        .map(|turn| centre_of_viewport() + Vector::new(turn.cos(), turn.sin()) * 100.0)
        .collect()
}

/// A brush in hand, `radius_mm` across from its middle, or its largest.
fn take_up(app: &mut Hani, kind: BrushKind, radius_mm: Option<f32>) {
    update(app, Message::BrushKindChanged(kind));
    let radius = radius_mm.unwrap_or(MAX_RADIUS_MM);
    update(app, Message::BrushRadiusChanged(radius));
    update(app, Message::BrushStrengthChanged(0.5));
    update(app, Message::Frame);
}

/// One operation: the model it is done to, what is done before the counting
/// starts, and what is counted.
struct Operation {
    name: &'static str,
    voxel: f32,
    masked: bool,
    ready: fn(&mut Hani),
    does: fn(&mut Hani, &mut Meter),
}

fn operations() -> Vec<Operation> {
    let on = |name, ready: fn(&mut Hani), does: fn(&mut Hani, &mut Meter)| Operation {
        name,
        voxel: FINE,
        masked: true,
        ready,
        does,
    };
    let strokes = |app: &mut Hani, meter: &mut Meter| meter.drags(app, &across_the_edge());
    let pull = |app: &mut Hani, meter: &mut Meter| {
        meter.drags(app, &moves((400.0, 300.0), (0.0, -3.0), 24));
    };
    let ball_chosen = |app: &mut Hani| chosen(app, Insert::Shape(Form::Ball));
    let sets_down = |app: &mut Hani, meter: &mut Meter| {
        meter.drags(app, &moves((400.0, 300.0), (30.0, 0.0), 8));
        // Put away, which is what joins it to the body.
        meter.say(app, Message::Add(AddMessage::Chosen(None)));
    };
    vec![
        on("Draw, 3 mm", |app| take_up(app, BrushKind::Draw, Some(3.0)), strokes),
        on(
            "Draw, 3 mm, on a row of a folder",
            |app| {
                let body = app.doc.active();
                update(
                    app,
                    Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube)),
                );
                update(app, Message::Outliner(OutlinerMessage::Selected(body)));
                update(app, Message::Boolean(BooleanMessage::WithBelow(BoolOp::Add)));
                assert!(app.doc.inside_boolean(body), "{}", app.status);
                take_up(app, BrushKind::Draw, Some(3.0));
            },
            strokes,
        ),
        on("Draw, largest", |app| take_up(app, BrushKind::Draw, None), strokes),
        on("Smooth, largest", |app| take_up(app, BrushKind::Smooth, None), strokes),
        on("Move, largest, over a mask", |app| take_up(app, BrushKind::Move, None), pull),
        Operation {
            masked: false,
            ..on("Move, largest, no mask", |app| take_up(app, BrushKind::Move, None), pull)
        },
        on(
            "Paint, 3 mm",
            |app| {
                update(app, Message::Painting(PaintingMessage::Colour([0, 0, 200])));
                take_up(app, BrushKind::Paint, Some(3.0));
            },
            strokes,
        ),
        on("A ball set down, 240 px", ball_chosen, sets_down),
        Operation {
            masked: false,
            ..on("A ball set down, 240 px, no mask", ball_chosen, sets_down)
        },
        on(
            "A map set down, at its largest",
            |app| chosen(app, Insert::Map(MapOf::BuiltIn(BuiltInMap::Stud))),
            |app, meter| {
                meter.drags(app, &moves((400.0, 300.0), (-425.0, 0.0), 8));
                meter.say(app, Message::Add(AddMessage::Chosen(None)));
            },
        ),
        on(
            "A straight cut",
            |app| cut_taken_up(app, Shape::Line),
            |app, meter| {
                cuts_straight(app, meter);
                meter.lands(app);
            },
        ),
        on(
            "A drawn cut, a loop",
            |app| cut_taken_up(app, Shape::Freehand),
            |app, meter| {
                meter.drags(app, &round_the_middle());
                meter.lands(app);
            },
        ),
        on("A revolve", a_revolve_armed, |app, meter| {
            let bodies = app.doc.body_count();
            revolves(app, meter);
            meter.lands(app);
            assert_eq!(app.doc.body_count(), bodies + 1, "not spun: {}", app.status);
        }),
        on("A merge of two bodies", two_large_bodies, merges),
        Operation {
            voxel: 2.0 * FINE,
            ..on(
                "A resample to half the voxel",
                |_| {},
                |app, meter| {
                    meter.say(app, Message::Size(SizeMessage::Resample(FINE)));
                    meter.lands(app);
                    assert_eq!(app.doc.voxel_size(), FINE, "{}", app.status);
                },
            )
        },
        on(
            "An undo of the wide Smooth",
            |app| {
                take_up(app, BrushKind::Smooth, None);
                unread(app, |app, meter| meter.drags(app, &across_the_edge()));
            },
            undoes,
        ),
        on("A save", |_| {}, saves),
        on("A merge of a small body into the large", a_small_body_above, merges),
        on(
            "An undo of that merge",
            |app| {
                a_small_body_above(app);
                unread(app, merges);
            },
            undoes,
        ),
        on("A split into loose parts", loose, splits),
        on(
            "An undo of that split",
            |app| {
                joined_by(app, loose_ball);
                unread(app, splits);
            },
            undoes,
        ),
        on("A split along the mask", |_| {}, splits_by_the_mask),
        on("An undo of the split along the mask", |app| unread(app, splits_by_the_mask), undoes),
        on("A part, with keys", part_taken_up, parts),
        on(
            "An undo of the part",
            |app| {
                part_taken_up(app);
                unread(app, parts);
            },
            undoes,
        ),
        on("A ring cut of an arm", |app| joined_by(app, arm), cuts_the_arm_off),
        on(
            "An undo of the ring cut",
            |app| {
                joined_by(app, arm);
                unread(app, cuts_the_arm_off);
            },
            undoes,
        ),
        on("A twist", |_| {}, |app, meter| deforms(app, meter, DeformKind::Twist)),
        on("A bend", |_| {}, |app, meter| deforms(app, meter, DeformKind::Bend)),
        on("A taper", |_| {}, |app, meter| deforms(app, meter, DeformKind::Taper)),
        on(
            "A bulk",
            |_| {},
            |app, meter| {
                reshapes(app, meter, Message::Form(FormMessage::BulkApplied), "bulked");
            },
        ),
        on(
            "A detail gain",
            |_| {},
            |app, meter| {
                reshapes(app, meter, Message::Form(FormMessage::DetailGainApplied), "detail at");
            },
        ),
        on(
            "A shell",
            |_| {},
            |app, meter| {
                reshapes(app, meter, Message::Hollow(HollowMessage::ShellApplied), "hollowed");
            },
        ),
        on(
            "An extract",
            |_| {},
            |app, meter| {
                reshapes(app, meter, Message::Hollow(HollowMessage::ExtractApplied), "extracted");
            },
        ),
        on(
            "An extract, peeled off",
            |app| {
                update(app, Message::Hollow(HollowMessage::PeelChosen(true)));
            },
            |app, meter| {
                reshapes(app, meter, Message::Hollow(HollowMessage::ExtractApplied), "peeled");
            },
        ),
        on(
            "A resize",
            |_| {},
            |app, meter| {
                meter.say(app, Message::Size(SizeMessage::Longest(90.0)));
                assert!(app.status.starts_with("working size 90"), "{}", app.status);
            },
        ),
        on("A small body deleted beside the large", a_small_body_above, |app, meter| {
            meter.say(app, Message::Outliner(OutlinerMessage::Deleted));
            if app.question.is_some() {
                meter.say(app, Message::Outliner(OutlinerMessage::DeleteConfirmed));
            }
            assert_eq!(app.doc.body_count(), 1, "{}", app.status);
        }),
        on(
            "An undo of a small body added",
            |app| {
                chosen(app, Insert::Shape(Form::Ball));
                update(app, Message::Add(AddMessage::SeparateToggled(true)));
                unread(app, |app, meter| {
                    meter.drags(app, &moves((400.0, 300.0), (10.0, 0.0), 5));
                    meter.say(app, Message::Add(AddMessage::Chosen(None)));
                });
                assert_eq!(app.doc.body_count(), 2, "{}", app.status);
            },
            undoes,
        ),
    ]
}

/// Does `work` before the counting starts, and has every mesh of what it left
/// drawn, so that they are there to be compared with.
fn unread(app: &mut Hani, work: fn(&mut Hani, &mut Meter)) {
    let mut unread = Meter { before: None, card: None, spending: Spending::default() };
    work(app, &mut unread);
    meshed_whole(app);
}

fn undoes(app: &mut Hani, meter: &mut Meter) {
    meter.say(app, Message::Undo);
}

/// A ball of 8 mm that touches nothing of the large one.
fn loose_ball(at: Vec3) -> f32 {
    (at - Vec3::X * 45.0).length() - 8.0
}

/// A rod of 5 mm out of the side of the large ball.
fn arm(at: Vec3) -> f32 {
    ((at.x - 38.0).abs() - 14.0).max(Vec3::new(0.0, at.y, at.z).length() - 5.0)
}

/// Join a shape, given by its distance in millimetres, to the large ball.
fn joined_by(app: &mut Hani, shape: fn(Vec3) -> f32) {
    let volume = app.doc.active_volume_mut();
    let voxel = volume.voxel_size();
    volume.begin_stroke();
    volume.edit_box(Vec3::new(20.0, -12.0, -12.0), Vec3::new(56.0, 12.0, 12.0), |at, was| {
        was.min(shape(at) / voxel).clamp(hani_core::brick::INSIDE, hani_core::brick::OUTSIDE)
    });
    volume.end_stroke();
    app.remesh_dirty();
}

/// A small ball half in the large one, a body of its own in the row above.
fn a_small_body_above(app: &mut Hani) {
    let mut small = hani_core::Volume::new(app.doc.voxel_size());
    small.seed_sphere(Vec3::X * 30.0, 8.0);
    let id = app.doc.insert_body(0, 0, "Small", small);
    update(app, Message::Outliner(OutlinerMessage::Selected(id)));
    app.remesh_dirty();
}

fn cuts_straight(app: &mut Hani, meter: &mut Meter) {
    meter.drags(app, &moves((250.0, 300.0), (30.0, 0.0), 10));
}

fn a_revolve_armed(app: &mut Hani) {
    update(app, Message::Revolve(RevolveMessage::Armed(true)));
    update(app, Message::Sketch(SketchMessage::RevolveEdit(false)));
}

fn revolves(app: &mut Hani, meter: &mut Meter) {
    let axis = app.revolve_axis_x().unwrap_or(400.0);
    meter.drags(app, &moves((axis + 100.0, 150.0), (0.0, 10.0), 30));
}

fn two_large_bodies(app: &mut Hani) {
    chosen(app, Insert::Shape(Form::Ball));
    update(app, Message::Add(AddMessage::SeparateToggled(true)));
    let points = moves((400.0, 300.0), (30.0, 0.0), 5);
    press(app, points[0]);
    for position in points {
        let moved = PointerEvent::Moved { position, size: SIZE };
        update(app, Message::Pointer(moved));
        update(app, Message::Frame);
    }
    release(app);
    update(app, Message::Add(AddMessage::Chosen(None)));
    assert_eq!(app.doc.body_count(), 2, "{}", app.status);
    // The large body into the small one: a new body goes in below,
    // and a merge goes down, so this is the way it is without the
    // rows being put in another order first.
    let upper = app.doc.nodes()[0].id;
    update(app, Message::Outliner(OutlinerMessage::Selected(upper)));
}

fn merge_begun(app: &mut Hani, meter: &mut Meter) {
    meter.say(app, Message::Outliner(OutlinerMessage::MergedDown));
    if app.question.is_some() {
        meter.say(app, Message::Outliner(OutlinerMessage::MergeConfirmed));
    }
}

fn merges(app: &mut Hani, meter: &mut Meter) {
    merge_begun(app, meter);
    meter.lands(app);
    assert_eq!(app.doc.body_count(), 1, "{}", app.status);
}

fn loose(app: &mut Hani) {
    joined_by(app, loose_ball);
}

fn splits(app: &mut Hani, meter: &mut Meter) {
    meter.say(app, Message::Outliner(OutlinerMessage::Split));
    meter.lands(app);
    meter.say(app, Message::Outliner(OutlinerMessage::SplitConfirmed));
    meter.lands(app);
    assert_eq!(app.doc.body_count(), 2, "{}", app.status);
}

fn deforms(app: &mut Hani, meter: &mut Meter, kind: DeformKind) {
    update(app, Message::Deform(DeformMessage::Kind(kind)));
    let does = ["twisted", "bent", "tapered"];
    let at = DeformKind::ALL.iter().position(|each| *each == kind).expect("one of them");
    reshapes(app, meter, Message::Deform(DeformMessage::Applied), does[at]);
}

fn reshapes(app: &mut Hani, meter: &mut Meter, message: Message, says: &str) {
    meter.say(app, message);
    assert!(app.status.starts_with(says), "{}", app.status);
}

fn splits_by_the_mask(app: &mut Hani, meter: &mut Meter) {
    meter.say(app, Message::Mask(MaskMessage::SplitOff));
    meter.lands(app);
    assert_eq!(app.doc.body_count(), 2, "{}", app.status);
}

/// Part, set to Line.
fn part_taken_up(app: &mut Hani) {
    take_up_part_with_a_line(app);
    assert!(app.tool == Tool::Part && !app.measure.armed, "{}", app.status);
}

fn part_begun(app: &mut Hani, meter: &mut Meter) {
    meter.drags(app, &moves((80.0, 300.0), (64.0, 0.0), 10));
}

fn parts(app: &mut Hani, meter: &mut Meter) {
    part_begun(app, meter);
    meter.lands(app);
    assert_eq!(app.doc.body_count(), 2, "{}", app.status);
}

fn ring_cut_begun(app: &mut Hani, meter: &mut Meter) {
    let (body, volume) = (app.doc.active(), app.doc.active_volume());
    let disc = volume.propose_cut(Vec3::new(40.0, 0.0, 5.0), -Vec3::Z, Vec3::Z, 8.0);
    set_proposal(app, body, &disc.expect("a cut round the arm"));
    meter.say(app, Message::Ring(RingMessage::Split));
}

fn cuts_the_arm_off(app: &mut Hani, meter: &mut Meter) {
    ring_cut_begun(app, meter);
    meter.lands(app);
    assert_eq!(app.doc.body_count(), 2, "{}", app.status);
}

fn chosen(app: &mut Hani, what: Insert) {
    update(app, Message::Add(AddMessage::Chosen(Some(what))));
    update(app, Message::Frame);
}

fn cut_taken_up(app: &mut Hani, shape: Shape) {
    update(app, Message::ToolChanged(Tool::Cut));
    update(app, Message::Sketch(SketchMessage::Shape(shape)));
    update(app, Message::Frame);
}

/// The message the file dialog sends, the writer's thread, and the answer.
fn saves(app: &mut Hani, meter: &mut Meter) {
    let folder = Scratch::new("profile");
    app.net = crate::app::net::Net::at(folder.join("autosave.hani"));
    app.recent = crate::recent::Recent::load_from(Some(folder.join("recent")));
    let path = folder.join("kept.hani");
    meter.say(app, Message::Save(SaveMessage::Chosen(Some(path.clone()))));
    meter.waits(app, |app| app.autosave.writer.settle());
    meter.say(app, Message::Save(SaveMessage::Answered));
    assert!(app.status.starts_with("saved"), "{}", app.status);
    meter.spending.file_bytes = std::fs::metadata(&path).expect("the file").len();
}

impl Operation {
    fn played(&self, meter: fn(&mut Hani) -> Meter) -> Spending {
        let mut app = model(self.voxel, self.masked);
        (self.ready)(&mut app);
        let mut meter = meter(&mut app);
        meter.spending.model = app.doc.totals();
        (self.does)(&mut app, &mut meter);
        if let Some(before) = &mut meter.before {
            assert_eq!(before.left_as_it_was(&mut app), 0, "{}: drawn as it was", self.name);
        }
        meter.spending
    }
}

fn millions(count: u64) -> f64 {
    count as f64 / 1.0e6
}

fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

/// What is left of `whole` once its parts are taken out of it.
fn rest_of(whole: Duration, parts: &tally::Spent) -> Duration {
    whole.saturating_sub(parts.all())
}

/// What the common operations copy, visit, mark and mesh, beside what they
/// changed. The same on any machine and at any load. Printed, not asserted,
/// and run by itself, since it turns on counters the whole process shares:
///
/// ```text
/// cargo test --release -p hani-app -- --ignored --nocapture what_the_operations_count
/// ```
#[test]
#[ignore = "a measurement, not a test"]
fn what_the_operations_count() {
    tally::count_everywhere(true);
    println!(
        "| Operation | Messages | Visited, M | Changed, M | Marked | Drawn differently \
         | Drawn by no body before | Copied, MB | Written, MB |\n|---|---|---|---|---|---|---|---|---|"
    );
    for operation in operations() {
        let spent = operation.played(|app| Meter::counting(app));
        let written = if spent.file_bytes > 0 { spent.file_bytes } else { spent.changed.bytes() };
        println!(
            "| {} | {} | {:.2} | {:.2} | {} | {} | {} | {:.1} | {:.1} |",
            operation.name,
            spent.messages,
            millions(spent.visited.iter().sum()),
            millions(spent.changed.all_voxels()),
            spent.marked,
            spent.drawn_differently,
            spent.drawn_by_none,
            millions(spent.copied_bytes),
            millions(written),
        );
        eprintln!(
            "    {}: {} bricks dense of the field, {} of the mask, {} of the paint; field, mask, paint visited {:?}, changed {:?}, {} bricks \
             whole; {} meshed, {} handed on",
            operation.name,
            spent.model.dense_bricks,
            spent.model.mask_dense_bricks,
            spent.model.paint_dense_bricks,
            spent.visited,
            spent.changed.voxels,
            spent.changed.whole,
            spent.meshed,
            spent.handed_on,
        );
    }
    tally::count_everywhere(false);
}

/// How long the same operations take, and how long of it is copying,
/// visiting and meshing. A pass over all the grids at once
/// (`Volume::edit_together`, a Move's) is charged whole to the field, and not
/// to the mask or the paint it writes beside it. Run alone, on a machine with
/// nothing else to do:
///
/// ```text
/// cargo test --release -p hani-app -- --ignored --nocapture what_the_operations_take
/// ```
#[test]
#[ignore = "a measurement, not a test"]
fn what_the_operations_take() {
    tally::clock(true);
    println!(
        "| Operation | Whole, ms | Planning | Copying | Visiting the field | the mask | the paint \
         | Scanning | Marking | Meshing | The rest | Longest message | Upload | until done | Blocks | with a surface \
         | most at once | MB |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|"
    );
    for operation in operations() {
        let spent = operation.played(Meter::timing_with_uploads);
        let parts = spent.parts;
        let [field, mask, paint] = parts.visiting;
        println!(
            "| {} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} \
             | {:.1} | {:.1} | {} | {} | {} | {:.1} |",
            operation.name,
            ms(spent.whole),
            ms(parts.planning),
            ms(parts.copying),
            ms(field),
            ms(mask),
            ms(paint),
            ms(parts.scanning),
            ms(parts.marking),
            ms(parts.meshing),
            ms(rest_of(spent.whole, &parts)),
            ms(spent.longest),
            ms(spent.uploaded.on_the_thread),
            ms(spent.uploaded.until_done),
            spent.uploaded.blocks,
            spent.uploaded.with_a_surface,
            spent.uploaded.most,
            millions(spent.uploaded.bytes),
        );
        let longest = &spent.longest_parts;
        eprintln!(
            "    {}: {} blocks handed on; the longest was {}, planning {:.1}, copying {:.1}, visiting {:.1?}, scanning {:.1}, marking {:.1}, meshing {:.1}, the rest {:.1}",
            operation.name,
            spent.uploaded.handed_on,
            spent.longest_was,
            ms(longest.planning),
            ms(longest.copying),
            longest.visiting.map(ms),
            ms(longest.scanning),
            ms(longest.marking),
            ms(longest.meshing),
            ms(rest_of(spent.longest, longest)),
        );
    }
    tally::clock(false);
}

/// What takes a brush in hand at a radius in millimetres.
type TakenUp = fn(&mut Hani, f32);

/// The strokes of [`what_a_stamp_costs`]: each brush at 12, 48 and 100 voxels,
/// on the bare ball, and Draw on the ball painted and masked.
fn stamped() -> Vec<(String, bool, TakenUp, f32)> {
    let kinds: [(&str, bool, TakenUp); 9] = [
        ("Draw", false, |app, mm| take_up(app, BrushKind::Draw, Some(mm))),
        ("Clay", false, |app, mm| take_up(app, BrushKind::Clay, Some(mm))),
        ("Ridge, a push and a gather", false, |app, mm| preset_taken_up(app, "Ridge", mm)),
        ("Clay strips, a layer", false, |app, mm| preset_taken_up(app, "Clay strips", mm)),
        ("Move", false, |app, mm| take_up(app, BrushKind::Move, Some(mm))),
        ("Smooth", false, |app, mm| take_up(app, BrushKind::Smooth, Some(mm))),
        ("Mask", false, |app, mm| {
            update(app, Message::ToolChanged(Tool::Mask));
            update(app, Message::BrushRadiusChanged(mm));
            update(app, Message::Frame);
        }),
        ("Paint, loaded", false, |app, mm| {
            update(app, Message::Painting(PaintingMessage::Colour([0, 0, 200])));
            take_up(app, BrushKind::Paint, Some(mm));
        }),
        ("Draw, painted and masked", true, |app, mm| take_up(app, BrushKind::Draw, Some(mm))),
    ];
    let mut strokes = Vec::new();
    for (name, dressed, ready) in kinds {
        for voxels in [12.0, 48.0, 100.0] {
            strokes.push((format!("{name}, {voxels}"), dressed, ready, voxels));
        }
    }
    strokes.push((
        "Rivet row, 62".to_string(),
        false,
        |app, mm| preset_taken_up(app, "Rivet row", mm),
        62.0,
    ));
    strokes
}

fn preset_taken_up(app: &mut Hani, name: &str, radius_mm: f32) {
    let palette = app.studio.presets.palette();
    let at = palette.iter().position(|(preset, _)| preset.name == name).expect("a brush of it");
    update(app, Message::Studio(crate::message::StudioMessage::PresetChosen(at)));
    update(app, Message::BrushRadiusChanged(radius_mm));
    update(app, Message::Frame);
}

/// What a stamp costs by its size, from 12 voxels to the largest there is: its
/// counts, and then its time by its parts, of a stroke's first stamp, of the
/// middle one of the others and of the worst of them (issue 589). Run alone:
///
/// ```text
/// cargo test --release -p hani-app -- --ignored --nocapture what_a_stamp_costs
/// ```
///
/// `HANI_STAMPS=Draw` plays those whose name has that in it.
#[test]
#[ignore = "a measurement, not a test"]
fn what_a_stamp_costs() {
    let wanted = std::env::var("HANI_STAMPS").unwrap_or_default();
    let played = |meter: fn(&Hani) -> Meter, times: usize| {
        let wanted = wanted.clone();
        let strokes = stamped().into_iter().filter(move |(name, ..)| name.contains(&wanted));
        strokes.map(move |(name, dressed, ready, voxels)| {
            let strokes = (0..times)
                .map(|_| {
                    let mut app = if dressed { model(FINE, true) } else { app() };
                    if !dressed {
                        resampled_to(&mut app, FINE);
                        app.viewport_size = Vec2::new(SIZE.x, SIZE.y);
                    }
                    ready(&mut app, voxels * FINE);
                    meshed_whole(&mut app);
                    let mut meter = meter(&app);
                    // A row's stamps lie a stamp apart: it wants the longer way.
                    let row = name.starts_with("Rivet row");
                    let path = if row { round_the_middle() } else { across_the_edge() };
                    meter.lays(&mut app, &path);
                    assert!(meter.spending.each.len() > 2, "{name}: {}", app.status);
                    meter.spending.each
                })
                .collect::<Vec<_>>();
            (name, strokes)
        })
    };

    tally::count_everywhere(true);
    println!(
        "| Stamp | Which | Visited, K | Changed, K | Bricks changed | marked | drawn differently \
         | Copied, MB |\n|---|---|---:|---:|---:|---:|---:|---:|"
    );
    for (name, strokes) in played(Meter::counting, 1) {
        let mut stamps = strokes.into_iter().next().expect("one stroke");
        let first = stamps.remove(0);
        stamps.sort_by_key(|stamp| stamp.visited);
        for (which, stamp) in [("first", &first), ("middle", &stamps[stamps.len() / 2])] {
            println!(
                "| {name} | {which} | {:.0} | {:.0} | {} | {} | {} | {:.1} |",
                stamp.visited as f64 / 1.0e3,
                stamp.changed.0 as f64 / 1.0e3,
                stamp.changed.1,
                stamp.marked,
                stamp.differently,
                millions(stamp.copied_bytes),
            );
        }
    }
    tally::count_everywhere(false);

    tally::clock(true);
    println!(
        "\n| Stamp | Which | Whole, ms | Planning | Copying | Visiting | Scanning | Marking \
         | Meshing | The rest | Stamps |\n|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|"
    );
    for (name, strokes) in played(Meter::timing, 5) {
        let (mut first, mut later) = (Vec::new(), Vec::new());
        for stroke in strokes {
            for (at, stamp) in stroke.into_iter().enumerate() {
                if at == 0 { first.push(stamp) } else { later.push(stamp) }
            }
        }
        first.sort_by_key(|stamp| stamp.took);
        later.sort_by_key(|stamp| stamp.took);
        let rows = [
            ("first", &first[first.len() / 2]),
            ("middle", &later[later.len() / 2]),
            ("worst", &later[later.len() - 1]),
        ];
        for (which, stamp) in rows {
            let parts = &stamp.parts;
            println!(
                "| {name} | {which} | {:.1} | {:.2} | {:.2} | {:.2} | {:.2} | {:.2} | {:.2} \
                 | {:.2} | {} |",
                ms(stamp.took),
                ms(parts.planning),
                ms(parts.copying),
                ms(parts.visiting.iter().sum()),
                ms(parts.scanning),
                ms(parts.marking),
                ms(parts.meshing),
                ms(rest_of(stamp.took, parts)),
                stamp.stamps,
            );
        }
    }
    tally::clock(false);
}

/// How long the window's own messages take while a long work runs beside it:
/// six short strokes of a 3 mm Draw, with nothing beside them, a resample to
/// half the voxel, and a Smooth of the whole body. The press that begins the
/// work is not in them. Run alone, on a machine with nothing else to do:
///
/// ```text
/// cargo test --release -p hani-app -- --ignored --nocapture what_strokes_take_beside_long_work
/// ```
#[test]
#[ignore = "a measurement, not a test"]
fn what_strokes_take_beside_long_work() {
    println!(
        "| Beside the strokes | Messages | All of them, ms | The longest, ms | It was \
         | Ran to the last stroke's end |\n|---|---|---|---|---|---|"
    );
    for (beside, press) in [
        ("Nothing", None),
        ("A resample to half the voxel", Some(Message::Size(SizeMessage::Resample(FINE)))),
        ("A Smooth of the whole body", Some(Message::SmoothBody(SmoothBodyMessage::Applied))),
    ] {
        let mut app = model(2.0 * FINE, true);
        take_up(&mut app, BrushKind::Draw, Some(3.0));
        if let Some(press) = press {
            update(&mut app, press);
            assert!(app.long_work.is_running(), "{}", app.status);
        }
        let mut meter = Meter::timing(&app);
        for stroke in 0..6 {
            let down = 280.0 + 10.0 * stroke as f32;
            meter.drags(&mut app, &moves((400.0, down), (4.0, 0.0), 10));
        }
        let ran = app.long_work.is_running();
        app.long_work.wait_for_the_answer();
        let spent = meter.spending;
        println!(
            "| {beside} | {} | {:.1} | {:.1} | {} | {} |",
            spent.messages,
            ms(spent.whole),
            ms(spent.longest),
            spent.longest_was,
            if ran { "yes" } else { "no" },
        );
    }
}

/// How long a long work goes on after it is told to stop, at each tenth of its
/// way: from the stop to its worker's end, which is when what it holds is let
/// go. And how far it says it is at each tenth of its time, which is what its
/// parts are weighed by. Run alone, on a machine with nothing else to do:
///
/// ```text
/// cargo test --release -p hani-app -- --ignored --nocapture what_a_stop_takes
/// ```
#[test]
#[ignore = "a measurement, not a test"]
fn what_a_stop_takes() {
    println!("| The work | Whole, ms | Says, % at each tenth of it | A stop at each, ms |");
    println!("|---|---|---|---|");
    type Step = fn(&mut Hani);
    type Press = fn(&mut Hani, &mut Meter);
    let nothing: Step = |_| {};
    let works: [(&str, f32, Step, Press); 12] = [
        ("A resample to half the voxel", 2.0 * FINE, nothing, |app, meter| {
            meter.say(app, Message::Size(SizeMessage::Resample(FINE)));
        }),
        ("A resample to twice the voxel", FINE, nothing, |app, meter| {
            meter.say(app, Message::Size(SizeMessage::Resample(2.0 * FINE)));
        }),
        ("A Smooth of the whole body", FINE, nothing, |app, meter| {
            meter.say(app, Message::SmoothBody(SmoothBodyMessage::Applied));
        }),
        ("A merge of two bodies", FINE, two_large_bodies, merge_begun),
        (
            "A drawn cut, a loop",
            FINE,
            |app| cut_taken_up(app, Shape::Freehand),
            |app, meter| {
                meter.drags(app, &round_the_middle());
            },
        ),
        ("A straight cut", FINE, |app| cut_taken_up(app, Shape::Line), cuts_straight),
        ("A revolve", FINE, a_revolve_armed, revolves),
        ("The walk for loose parts", FINE, loose, |app, meter| {
            meter.say(app, Message::Outliner(OutlinerMessage::Split))
        }),
        (
            "A split into loose parts",
            FINE,
            |app| {
                loose(app);
                look_for_parts(app);
            },
            |app, meter| meter.say(app, Message::Outliner(OutlinerMessage::SplitConfirmed)),
        ),
        ("A split along the mask", FINE, nothing, |app, meter| {
            meter.say(app, Message::Mask(MaskMessage::SplitOff));
        }),
        ("A part, with keys", FINE, part_taken_up, part_begun),
        ("A ring cut of an arm", FINE, |app| joined_by(app, arm), ring_cut_begun),
    ];
    for (name, voxel, ready, press) in works {
        // Each on a model of its own: some put down the tool they are begun by.
        let begin = || {
            let mut app = model(voxel, true);
            ready(&mut app);
            let mut meter = Meter::timing(&app);
            press(&mut app, &mut meter);
            assert!(app.long_work.is_running(), "{name}: {}", app.status);
            app
        };
        let mut app = begin();
        let begun = Instant::now();
        app.long_work.wait_for_the_answer();
        let whole = begun.elapsed();
        let (mut says, mut took) = (Vec::new(), Vec::new());
        for tenth in 1..10 {
            let mut app = begin();
            let progress = app.long_work.watched().expect("it runs");
            std::thread::sleep(whole * tenth / 10);
            says.push(progress.thousandths() / 10);
            let asked = Instant::now();
            update(&mut app, Message::LongWorkStopped);
            while Arc::strong_count(&progress) > 1 {
                std::thread::sleep(Duration::from_micros(200));
            }
            took.push((ms(asked.elapsed()) * 10.0).round() / 10.0);
        }
        println!("| {name} | {:.0} | {says:?} | {took:?} |", ms(whole));
    }
}

/// What the table is read by, held to the engine's own comparisons on a small
/// ball: the voxels changed to the field before beside the field after, and
/// the bricks drawn differently to every mesh of the one body beside every
/// mesh of the other. With Creases on, since those meshes carry it.
#[test]
fn the_table_reads_what_changed_and_what_is_drawn_differently() {
    use hani_core::testing::{bricks_drawn_differently, meshes, voxels_that_differ};
    let mut app = with_ball(6.0);
    update(&mut app, Message::ShowCavityToggled);
    take_up(&mut app, BrushKind::Draw, Some(1.0));
    let mut meter = Meter::counting(&app);
    let field = app.doc.active_volume().duplicated(glam::IVec3::ZERO);
    let drawn = meshes(&field);

    let (position, size) = (centre_of_viewport(), SIZE);
    let button = PointerButton::Left;
    meter.say(&mut app, Message::Pointer(PointerEvent::Pressed { button, position, size }));

    let now = app.doc.active_volume();
    let (differ, _) = voxels_that_differ(&field, now);
    assert!(differ > 0, "the press laid nothing: {}", app.status);
    assert_eq!(meter.spending.changed.voxels, [differ as u64, 0, 0]);
    let differently = bricks_drawn_differently(&drawn, &meshes(now)).len();
    assert!(differently > 0, "nothing is drawn differently");
    assert_eq!(meter.spending.drawn_differently, differently as u64);
    assert!(meter.spending.meshed >= meter.spending.drawn_differently);

    meter.say(&mut app, Message::Frame);
    assert_eq!(meter.spending.changed.voxels, [differ as u64, 0, 0], "a frame changed voxels");
}
