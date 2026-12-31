// SPDX-License-Identifier: AGPL-3.0-only

//! Sculpting over paint carries it onto the surface the stroke makes.
//!
//! Asked for by the maintainer on 2026-11-27. The work is the core's,
//! `hani_core::paint::carry`; this says where, after each pointer event's
//! stamps: in the box each stamp's ball reaches, and in its mirrors' when
//! symmetry is on, since a field brush changes nothing outside its ball. And
//! after each lock of a Move, which carries paint itself and leaves some of
//! the band's edge without (`MoveStroke::carry_paint`).

use glam::Vec3;
use hani_core::{Brush, Stamp};

use super::{Hani, MIRROR_CENTRE};

impl Hani {
    /// Carry paint onto what this event's stamps, `brush` at `pressure`,
    /// brought into the surface's band.
    pub(super) fn carry_paint_after_stamps(&mut self, brush: Brush, pressure: f32) {
        if self.stamp_centres.is_empty() {
            return;
        }
        // The ball a stamp may change: the brush as the studio sizes it,
        // and no smaller than the brush as set.
        let reach = self.studio.sized(brush, pressure).radius.max(brush.radius);
        // One box for the stamps and one for each mirror of them: a box
        // round a stamp and its mirror would take in the body between.
        let mut boxes: Vec<(Vec3, Vec3)> = Vec::new();
        let twins = self.framed_symmetry().twins(MIRROR_CENTRE);
        for centre in &self.stamp_centres {
            let stamp = Stamp::new(*centre, Vec3::Z, hani_core::BrushDirection::Add);
            for (index, twin) in twins.stamps(&stamp).enumerate() {
                let at = twin.centre;
                let (low, high) = (at - Vec3::splat(reach), at + Vec3::splat(reach));
                match boxes.get_mut(index) {
                    Some(held) => *held = (held.0.min(low), held.1.max(high)),
                    None => boxes.push((low, high)),
                }
            }
        }
        let volume = self.doc.active_volume_mut();
        for (low, high) in boxes {
            let (lo, hi) = volume.voxel_bounds(low, high);
            volume.carry_paint_onto_new_surface(lo, hi);
        }
    }

    /// The Move under way, if one is, is done with what it has locked: carry
    /// paint onto what that brought into the band. Whether it did.
    pub(super) fn carry_paint_after_a_lock(&mut self) -> bool {
        let volume = self.brush_scratch.settle(self.doc.active_volume_mut());
        self.move_stroke.carry_paint(volume) > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{BrushMessage, FormMessage, PaintingMessage};
    use crate::message::{Message, PointerButton, PointerEvent};
    use hani_core::BrushKind;
    use hani_core::brick::NARROW_BAND;
    use iced::Vector;

    const SIZE: Vector = Vector { x: 800.0, y: 600.0 };

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    /// One stroke of the brush in hand, wiggled about the middle of the view.
    fn stroke(app: &mut Hani) {
        let middle = Vector::new(SIZE.x * 0.5, SIZE.y * 0.5);
        app.on_pointer(PointerEvent::Moved { position: middle, size: SIZE });
        app.on_pointer(PointerEvent::Pressed {
            button: PointerButton::Left,
            position: middle,
            size: SIZE,
        });
        for step in 0..40 {
            let wiggle = if step % 2 == 0 { 3.0 } else { -3.0 };
            app.on_pointer(PointerEvent::Moved {
                position: Vector::new(middle.x + wiggle, middle.y),
                size: SIZE,
            });
        }
        app.on_pointer(PointerEvent::Released { button: PointerButton::Left });
    }

    /// Where the surface is under the middle of the view, and the paint
    /// shown at the voxel there.
    fn under_the_middle(app: &Hani) -> (Vec3, [u8; 4]) {
        let at = app.surface_under(glam::Vec2::new(SIZE.x * 0.5, SIZE.y * 0.5)).expect("the ball");
        let voxel = (at / app.doc.voxel_size()).round().as_ivec3();
        (at, app.doc.active_volume().display_paint().at(voxel))
    }

    /// A ball coated red, then drawn out over the middle further than the
    /// paint's band reaches: the raised surface is red, not clay.
    #[test]
    fn drawing_over_paint_keeps_it_painted() {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        app.viewport_size = glam::Vec2::new(SIZE.x, SIZE.y);
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
        update(&mut app, Message::Painting(PaintingMessage::Colour([200, 0, 0])));
        update(&mut app, Message::Painting(PaintingMessage::Coated));
        let (before, painted) = under_the_middle(&app);
        assert!(painted[3] > 0 && painted[0] > painted[1], "the coat: {painted:?}");

        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
        update(&mut app, Message::Brush(BrushMessage::Strength(0.8)));
        let band = NARROW_BAND * app.doc.voxel_size();
        let mut strokes = 0;
        while under_the_middle(&app).0.distance(before) < band * 2.0 {
            stroke(&mut app);
            strokes += 1;
            assert!(strokes < 60, "sixty strokes did not raise the surface past the band");
        }
        let (after, shown) = under_the_middle(&app);
        assert!(
            shown[3] > 0,
            "{strokes} strokes raised it {:.2} mm and it is bare",
            after.distance(before)
        );
        assert_eq!(shown, painted, "raised {:.2} mm, it shows {shown:?}", after.distance(before));
    }

    /// A coated ball, its surface under the middle of the view and the paint
    /// shown there.
    fn coated() -> (Hani, Vec3, [u8; 4]) {
        coated_on(Hani::with_tablet(crate::tablet::Tablet::inert()))
    }

    /// `app`'s ball coated, its surface under the middle of the view and the
    /// paint shown there.
    fn coated_on(mut app: Hani) -> (Hani, Vec3, [u8; 4]) {
        app.viewport_size = glam::Vec2::new(SIZE.x, SIZE.y);
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
        update(&mut app, Message::Painting(PaintingMessage::Colour([200, 0, 0])));
        update(&mut app, Message::Painting(PaintingMessage::Coated));
        let (at, painted) = under_the_middle(&app);
        (app, at, painted)
    }

    /// Bulk keeps the coat on the surface it moves, past the band's depth.
    /// It always did (`hani_core::form`, which pulls each new surface voxel's
    /// paint from where it came from); this holds it from the application.
    ///
    /// On a 10 mm ball: the bulk is the same 2 mm out at any size, and the
    /// coat, the bulk and its redistance are each over the whole body
    /// (issue 195).
    #[test]
    fn a_bulk_keeps_the_paint_on_what_it_moves() {
        let (mut app, before, painted) = coated_on(crate::app::test_support::with_ball(10.0));
        update(&mut app, Message::Form(FormMessage::AmountChanged(2.0)));
        update(&mut app, Message::Form(FormMessage::BulkApplied));
        let (after, shown) = under_the_middle(&app);
        assert!(
            after.distance(before) > NARROW_BAND * app.doc.voxel_size(),
            "the bulk did not move it"
        );
        assert_eq!(shown, painted, "bulked {:.2} mm", after.distance(before));
    }

    /// The Move brush, pulling the ball's edge out past where it was, far
    /// enough to lock again on its way, keeps the coat on what it pulls out.
    /// What was in the band brings its paint: Move warps it with the material
    /// (`paint_travels_with_the_material_under_a_move` in the core).
    #[test]
    fn a_long_move_keeps_the_paint_on_what_it_pulls() {
        let (mut app, _, painted) = coated();
        // The ball's edge along the middle row of the view.
        let row = SIZE.y * 0.5;
        let edge = (0..SIZE.x as i32 / 2)
            .map(|step| SIZE.x * 0.5 + step as f32)
            .find(|x| app.surface_under(glam::Vec2::new(*x, row)).is_none())
            .expect("the ball ends in the view");
        let beyond = glam::Vec2::new(edge + 30.0, row);
        assert!(app.surface_under(beyond).is_none(), "the fixture: past the edge is the ball");
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Move)));
        update(&mut app, Message::Brush(BrushMessage::Radius(6.0)));
        let from = Vector::new(edge - 12.0, row);
        app.on_pointer(PointerEvent::Moved { position: from, size: SIZE });
        app.on_pointer(PointerEvent::Pressed {
            button: PointerButton::Left,
            position: from,
            size: SIZE,
        });
        for step in 1..=40 {
            app.on_pointer(PointerEvent::Moved {
                position: Vector::new(from.x + step as f32 * 2.0, row),
                size: SIZE,
            });
        }
        app.on_pointer(PointerEvent::Released { button: PointerButton::Left });
        let at = app.surface_under(beyond).expect("the move pulled nothing out past the edge");
        let voxel = (at / app.doc.voxel_size()).round().as_ivec3();
        let shown = app.doc.active_volume().display_paint().at(voxel);
        assert_eq!(shown, painted, "the pulled material at {at} shows {shown:?}");
    }

    /// The voxels of the body in the band that show clay. In it by more than a
    /// rounding, as solid clay warped can be.
    fn bare(app: &Hani) -> usize {
        let in_band = |distance: f32| distance.abs() < NARROW_BAND - 0.01;
        let volume = app.doc.active_volume();
        let paint = volume.display_paint();
        let cells = volume.brick_coords().flat_map(|coord| {
            (0..hani_core::BRICK_VOXELS as i32).map(move |index| {
                let side = hani_core::BRICK_DIM as i32;
                let (x, rest) = (index % side, index / side);
                coord.origin() + glam::IVec3::new(x, rest % side, rest / side)
            })
        });
        cells.filter(|at| in_band(volume.sample_voxel(*at)) && paint.at(*at)[3] == 0).count()
    }

    /// A drag that waits for a later move of its frame, when the stroke ends
    /// first, is laid before paint is carried and the lock let go: it leaves
    /// no clay in the band either.
    #[test]
    fn a_drag_laid_as_the_stroke_ends_leaves_no_clay() {
        let (mut app, ..) = coated();
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Move)));
        update(&mut app, Message::Brush(BrushMessage::Radius(4.0)));
        let (button, size) = (PointerButton::Left, SIZE);
        let from = Vector::new(SIZE.x * 0.5, SIZE.y * 0.5);
        app.on_pointer(PointerEvent::Pressed { button, position: from, size });
        app.batching = true;
        app.on_pointer(PointerEvent::Moved { position: from + Vector::new(12.0, 0.0), size });
        app.batching = false;
        assert!(app.rows_owed(), "the drag was laid at once");
        app.on_pointer(PointerEvent::Released { button });
        assert_eq!(app.history.stats().undo_entries, 2, "the coat and the drag");
        assert_eq!(bare(&app), 0);
    }

    /// A coated ball pulled out by the Move brush, through several locks, has
    /// no clay anywhere in its band when the button is up, in what is drawn
    /// and in one undo entry.
    #[test]
    fn a_long_move_leaves_no_clay_in_the_band() {
        let (mut app, ..) = coated();
        assert_eq!(bare(&app), 0, "the fixture");
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Move)));
        update(&mut app, Message::Brush(BrushMessage::Radius(4.0)));
        let from = Vector::new(SIZE.x * 0.5, SIZE.y * 0.5);
        let (button, size) = (PointerButton::Left, SIZE);
        app.on_pointer(PointerEvent::Moved { position: from, size });
        app.on_pointer(PointerEvent::Pressed { button, position: from, size });
        let (grabbed, mut locks) = (app.move_grab.expect("a grab"), 0);
        for step in 1..=40 {
            let held = app.move_grab;
            let position = Vector::new(from.x + step as f32 * 2.0, from.y);
            app.on_pointer(PointerEvent::Moved { position, size });
            locks += usize::from(app.move_grab != held);
        }
        assert!(locks > 1, "one lock from {grabbed}");
        let undone = app.history.stats().undo_entries;
        app.on_pointer(PointerEvent::Released { button });
        assert_eq!(bare(&app), 0);
        assert_eq!(app.history.stats().undo_entries, undone + 1);
        let mut left = Vec::new();
        app.doc.take_dirty(&mut left);
        assert!(left.is_empty(), "{} bricks wait to be drawn", left.len());
    }

    /// What carrying costs a pointer event of a Draw stroke over a coated
    /// ball, at the brush's starting size and at 10 mm: the time in
    /// `carry_paint_after_stamps` against the event's whole edit. Run with
    /// `--ignored --nocapture`; the numbers go in `docs/PERFORMANCE.md`.
    #[test]
    #[ignore]
    fn what_carrying_paint_costs() {
        for radius in [None, Some(10.0)] {
            let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
            app.viewport_size = glam::Vec2::new(SIZE.x, SIZE.y);
            update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
            update(&mut app, Message::Painting(PaintingMessage::Colour([200, 0, 0])));
            update(&mut app, Message::Painting(PaintingMessage::Coated));
            update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
            if let Some(radius) = radius {
                update(&mut app, Message::Brush(BrushMessage::Radius(radius)));
            }
            let middle = Vector::new(SIZE.x * 0.5, SIZE.y * 0.5);
            app.on_pointer(PointerEvent::Moved { position: middle, size: SIZE });
            app.on_pointer(PointerEvent::Pressed {
                button: PointerButton::Left,
                position: middle,
                size: SIZE,
            });
            let (mut carrying, mut editing, mut events) = (0.0_f64, 0.0_f64, 0);
            for step in 0..60 {
                let x = middle.x + (step % 20) as f32 * 4.0 - 40.0;
                let started = std::time::Instant::now();
                app.on_pointer(PointerEvent::Moved {
                    position: Vector::new(x, middle.y),
                    size: SIZE,
                });
                let whole = started.elapsed().as_secs_f64() * 1000.0;
                let brush = app.effective_brush();
                let timed = std::time::Instant::now();
                app.carry_paint_after_stamps(brush, 1.0);
                carrying += timed.elapsed().as_secs_f64() * 1000.0;
                editing += whole;
                events += 1;
            }
            app.on_pointer(PointerEvent::Released { button: PointerButton::Left });
            println!(
                "radius {:.1} mm: carrying {:.2} ms an event, the event's whole handling {:.2} ms, over {events}",
                app.brush.radius,
                carrying / f64::from(events),
                editing / f64::from(events),
            );
        }
    }
}
