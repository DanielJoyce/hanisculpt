// SPDX-License-Identifier: AGPL-3.0-only

//! What the common operations spend on what the engine does for all of them
//! (issue 667, step 1): one table over thirteen kinds of operation on one
//! large model, through the application's own messages and pointer events.
//!
//! **Counts first, and times apart.** The counts come from the engine's doors
//! (`hani_core::testing::tally`), and what they are held against does not:
//! the voxels that changed are found by reading the bodies before and after
//! each message ([`Kept`]), and the bricks drawn differently by the bytes of
//! the meshes the application made for the renderer. The same operations are
//! then played again with nothing counted and nothing compared, for the
//! times. How to run it is in `docs/PERFORMANCE.md`.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use iced::Vector;

use hani_core::solid::{BuiltInMap, Form};
use hani_core::testing::{Changed, Kept, digest_of, mesh_bytes, tally};
use hani_core::{BrickCoord, NodeId};

use super::adding::Insert;
use super::maps::MapOf;
use super::test_support::*;
use super::*;
use crate::message::{
    AddMessage, PaintTouch, PaintingMessage, PointerButton, PointerEvent, RevolveMessage,
    SketchMessage,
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

    /// The voxels changed since this was last asked, over every body. One
    /// that has left the document is not counted: nothing of it was written.
    fn changes(&mut self, app: &Hani) -> Changed {
        let mut changed = Changed::default();
        for (id, volume) in app.doc.bodies() {
            let kept = self.bodies.entry(id).or_insert_with(|| Kept::nothing(volume.voxel_size()));
            changed.add(kept.changes(volume));
        }
        self.bodies.retain(|id, _| app.doc.volume(*id).is_some());
        changed
    }

    /// The bricks meshed since this was last asked, and those of them whose
    /// mesh is not the one drawn before.
    fn drawn_differently(&mut self, app: &Hani) -> (u64, u64) {
        let (mut meshed, mut differently) = (0, 0);
        app.shared.drain_pending_for_tests(|body, coord, mesh| {
            meshed += 1;
            let now = (!mesh.is_empty()).then(|| digest_of(&mesh_bytes(mesh)));
            let was = match now {
                Some(digest) => self.drawn.insert((body, coord), digest),
                None => self.drawn.remove(&(body, coord)),
            };
            differently += u64::from(was != now);
        });
        (meshed, differently)
    }
}

/// What an operation came to: its counts when it was played to be counted,
/// its times when it was played to be timed.
#[derive(Default)]
struct Spending {
    dense_bricks: usize,
    messages: u32,
    copied_bytes: u64,
    visited: [u64; 3],
    marked: u64,
    changed: Changed,
    meshed: u64,
    drawn_differently: u64,
    file_bytes: u64,
    whole: Duration,
    parts: tally::Spent,
    longest: Duration,
    /// Which message was the longest, and what it spent.
    longest_was: String,
    longest_parts: tally::Spent,
}

/// Sends an operation's messages and reads what each one did.
struct Meter {
    /// Kept when the operation is counted, and `None` when it is timed.
    before: Option<Before>,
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
        Meter { before, spending: Spending::default() }
    }

    fn timing(app: &Hani) -> Self {
        app.shared.drain_pending_for_tests(|_, _, _| {});
        tally::spent();
        Meter { before: None, spending: Spending::default() }
    }

    fn say(&mut self, app: &mut Hani, message: Message) {
        let what = format!("{message:?}");
        self.does(app, &what, |app| update(app, message));
    }

    /// Work that is not a message of the application's: the writer's thread,
    /// waited for. It is in the whole and is nobody's longest message.
    fn waits(&mut self, app: &mut Hani, work: impl FnOnce(&mut Hani)) {
        let began = Instant::now();
        work(app);
        self.spending.whole += began.elapsed();
        self.reads(app);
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
        spending.parts.copying += parts.copying;
        spending.parts.visiting += parts.visiting;
        spending.parts.meshing += parts.meshing;
        if took > spending.longest {
            spending.longest = took;
            spending.longest_was = what.chars().take(40).collect();
            spending.longest_parts = parts;
        }
        self.reads(app);
    }

    fn reads(&mut self, app: &Hani) {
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
        let (meshed, differently) = before.drawn_differently(app);
        spending.meshed += meshed;
        spending.drawn_differently += differently;
        tally::taken();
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

/// The large model, or a smaller one of `voxel`: the starting ball painted
/// all over, with the half of it on the left of the view masked when
/// `masked`, the mask's edge eight voxels wide.
fn model(voxel: f32, masked: bool) -> Hani {
    let mut app = app();
    update(&mut app, Message::BrushKindChanged(BrushKind::Paint));
    update(&mut app, Message::PaintTouchChosen(PaintTouch::Fill));
    update(&mut app, Message::Painting(PaintingMessage::FillLike(255)));
    press(&mut app, centre_of_viewport());
    release(&mut app);
    assert!(!app.doc.active_volume().paint().is_empty(), "the fill painted nothing");
    if voxel != VOXEL_SIZE_MM {
        update(&mut app, Message::Resample(voxel));
    }
    if masked {
        mask_the_left_half(&mut app);
    }
    update(&mut app, Message::PaintTouchChosen(PaintTouch::Loaded));
    update(&mut app, Message::BrushKindChanged(BrushKind::Draw));
    update(&mut app, Message::Frame);
    app
}

/// By the volume's own door, as `feather_a_mask` of `app/replay.rs` lays its:
/// a stroke of the mask brush would leave the edge where the brush went.
fn mask_the_left_half(app: &mut Hani) {
    let across = |app: &Hani, x: f32| {
        app.surface_under(Vec2::new(SIZE.x / 2.0 + x, SIZE.y / 2.0)).expect("the ball is there")
    };
    let right = (across(app, 100.0) - across(app, -100.0)).normalize();
    let volume = app.doc.active_volume_mut();
    let coords: Vec<_> = volume.brick_coords().collect();
    for coord in coords {
        volume.edit_mask(coord.origin(), coord.max_voxel(), |cell, _, _| {
            ((0.5 - cell.as_vec3().dot(right) / 8.0).clamp(0.0, 1.0) * f32::from(u8::MAX)) as u8
        });
    }
    app.remesh_dirty();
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
    vec![
        on("Draw, 3 mm", |app| take_up(app, BrushKind::Draw, Some(3.0)), strokes),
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
        on(
            "A ball set down, 240 px",
            |app| chosen(app, Insert::Shape(Form::Ball)),
            |app, meter| {
                meter.drags(app, &moves((400.0, 300.0), (30.0, 0.0), 8));
                // Put away, which is what joins it to the body.
                meter.say(app, Message::Add(AddMessage::Chosen(None)));
            },
        ),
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
            |app, meter| meter.drags(app, &moves((250.0, 300.0), (30.0, 0.0), 10)),
        ),
        on(
            "A drawn cut, a loop",
            |app| cut_taken_up(app, Shape::Freehand),
            |app, meter| meter.drags(app, &round_the_middle()),
        ),
        on(
            "A revolve",
            |app| {
                update(app, Message::Revolve(RevolveMessage::Armed(true)));
                update(app, Message::Sketch(SketchMessage::RevolveEdit(false)));
            },
            |app, meter| {
                let bodies = app.doc.body_count();
                let axis = app.revolve_axis_x().unwrap_or(400.0);
                meter.drags(app, &moves((axis + 100.0, 150.0), (0.0, 10.0), 30));
                assert_eq!(app.doc.body_count(), bodies + 1, "not spun: {}", app.status);
            },
        ),
        on(
            "A merge of two bodies",
            |app| {
                update(app, Message::Add(AddMessage::SeparateToggled(true)));
                chosen(app, Insert::Shape(Form::Ball));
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
            },
            |app, meter| {
                meter.say(app, Message::BodyMergedDown);
                if app.pending_merge.is_some() {
                    meter.say(app, Message::BodyMergeConfirmed);
                }
                assert_eq!(app.doc.body_count(), 1, "{}", app.status);
            },
        ),
        Operation {
            voxel: 2.0 * FINE,
            ..on(
                "A resample to half the voxel",
                |_| {},
                |app, meter| {
                    meter.say(app, Message::Resample(FINE));
                    assert_eq!(app.doc.voxel_size(), FINE, "{}", app.status);
                },
            )
        },
        on(
            "An undo of the wide Smooth",
            |app| {
                take_up(app, BrushKind::Smooth, None);
                let mut unread = Meter { before: None, spending: Spending::default() };
                unread.drags(app, &across_the_edge());
            },
            |app, meter| meter.say(app, Message::Undo),
        ),
        on("A save", |_| {}, saves),
    ]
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
    meter.say(app, Message::SaveChosen(Some(path.clone())));
    meter.waits(app, |app| app.autosave.writer.settle());
    meter.say(app, Message::SaveAnswered);
    assert!(app.status.starts_with("saved"), "{}", app.status);
    meter.spending.file_bytes = std::fs::metadata(&path).expect("the file").len();
}

impl Operation {
    fn played(&self, meter: fn(&Hani) -> Meter) -> Spending {
        let mut app = model(self.voxel, self.masked);
        (self.ready)(&mut app);
        let mut meter = meter(&app);
        meter.spending.dense_bricks = app.doc.totals().dense_bricks;
        (self.does)(&mut app, &mut meter);
        meter.spending
    }
}

fn millions(count: u64) -> f64 {
    count as f64 / 1.0e6
}

fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

/// What the common operations spend on copying, on voxels that do not change
/// and on bricks drawn as they were, counted and then timed. Printed, not
/// asserted, and run alone:
///
/// ```text
/// cargo test --release -p hani-app -- --ignored --nocapture what_the_operations_share
/// ```
#[test]
#[ignore = "a measurement, not a test"]
fn what_the_operations_share() {
    tally::count_everywhere(true);
    println!(
        "| Operation | Messages | Visited, M | Changed, M | Marked | Drawn differently \
         | Copied, MB | Written, MB |\n|---|---|---|---|---|---|---|---|"
    );
    for operation in operations() {
        let spent = operation.played(Meter::counting);
        let written = if spent.file_bytes > 0 { spent.file_bytes } else { spent.changed.bytes() };
        println!(
            "| {} | {} | {:.2} | {:.2} | {} | {} | {:.1} | {:.1} |",
            operation.name,
            spent.messages,
            millions(spent.visited.iter().sum()),
            millions(spent.changed.all_voxels()),
            spent.marked,
            spent.drawn_differently,
            millions(spent.copied_bytes),
            millions(written),
        );
        eprintln!(
            "    {}: {} dense bricks; field, mask, paint visited {:.2?}, changed {:.2?}, {} \
             bricks whole; {} meshed",
            operation.name,
            spent.dense_bricks,
            spent.visited.map(millions),
            spent.changed.voxels.map(millions),
            spent.changed.whole,
            spent.meshed,
        );
    }
    tally::count_everywhere(false);

    tally::clock(true);
    println!(
        "\n| Operation | Whole, ms | Copying | Visiting | Meshing | The rest | Longest message \
         | Of it copying | visiting | meshing |\n|---|---|---|---|---|---|---|---|---|---|"
    );
    for operation in operations() {
        let spent = operation.played(Meter::timing);
        let parts = spent.parts;
        let rest = spent.whole.saturating_sub(parts.copying + parts.visiting + parts.meshing);
        println!(
            "| {} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} |",
            operation.name,
            ms(spent.whole),
            ms(parts.copying),
            ms(parts.visiting),
            ms(parts.meshing),
            ms(rest),
            ms(spent.longest),
            ms(spent.longest_parts.copying),
            ms(spent.longest_parts.visiting),
            ms(spent.longest_parts.meshing),
        );
        eprintln!("    {}: the longest was {}", operation.name, spent.longest_was);
    }
    tally::clock(false);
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
