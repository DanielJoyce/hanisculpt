// SPDX-License-Identifier: AGPL-3.0-only

//! The brushes the application offers that are more than one action, or that
//! lay another way, each through the door the application lays it by
//! (`stamp_field` in `app/studio.rs`, and `app/strokes.rs` for Move).
//!
//! A first stamp copies each brick it writes for the undo, and a later one of
//! the same stroke only those that are new to it. That copy is the same for
//! every brush, so a brush has both only where more than that differs, and
//! Clay has both to show it. Nearly all at 48 voxels: the small stamp of one
//! loop is in `action/`, and here where the loop is another.

use glam::Vec3;

use super::actions::brush;
use super::samples::{Coat, Shape, VOXEL, sample};
use super::{Case, RADII};
use crate::brush::alpha::{Alpha, BuiltIn};
use crate::brush::compound::{Actions, Compound, Layer};
use crate::brush::stamp::{Placement, StampGesture};
use crate::brush::{Brush, BrushKind, BrushScratch, MoveStroke, Symmetry};
use crate::volume::Volume;

/// How many stamps a later one comes after: as many as reach a place on the
/// stroke's line before the one that is set down on it.
const BEFORE: usize = 3;

/// How a brush is laid.
#[derive(Clone, Copy)]
enum Lays {
    /// One of the classic brushes as it comes, which has a writer of its own.
    Classic(Brush),
    /// A mix of actions, each stamp on what the last one left.
    BuildsUp(Compound),
    /// One layer a stroke: each stamp from the field before the stroke.
    OneLayer(Compound),
    /// A picture pressed in, half as wide as this in millimetres, and dragged
    /// out: a later stamp is the same one, larger.
    Picture(f32),
}

/// A brush of so many voxels in radius.
type OfSize<'a> = &'a dyn Fn(f32) -> Lays;

struct Stroke {
    volume: Volume,
    scratch: BrushScratch,
    layer: Layer,
    gesture: StampGesture,
    picture: Alpha,
    lays: Lays,
    radius: f32,
}

impl Stroke {
    fn begun(lays: Lays, coat: Coat, radius: f32) -> Self {
        let mut volume = sample(Shape::Bumpy, coat);
        volume.begin_stroke();
        let (mut layer, mut gesture) = (Layer::new(), StampGesture::new());
        layer.begin(true);
        layer.up_to(radius);
        gesture.begin();
        let (scratch, picture) = (BrushScratch::new(), Alpha::built_in(BuiltIn::Rivet));
        Self { volume, scratch, layer, gesture, picture, lays, radius }
    }

    /// The stamp of this place in the stroke, and the paint carried after it.
    fn stamp(&mut self, index: usize) {
        let Self { volume, scratch, layer, gesture, picture, radius, .. } = self;
        let stamp = Shape::Bumpy.stamp(index as f32 * *radius * 0.25);
        match self.lays {
            Lays::Classic(brush) => brush.apply(volume, &stamp, scratch),
            Lays::BuildsUp(brush) => brush.apply(volume, &stamp, None, scratch),
            Lays::OneLayer(brush) => brush.lay(volume, &stamp, None, layer, scratch),
            Lays::Picture(half) => {
                let at = Shape::Bumpy.stamp(0.0);
                let placement = Placement {
                    centre: at.centre,
                    normal: at.normal,
                    up: Vec3::Z,
                    radius: half * (0.9 + 0.03 * index as f32),
                    height: 0.35,
                };
                let field = scratch.settle(volume);
                gesture
                    .apply(field, picture, &placement, Symmetry::default(), Vec3::ZERO)
                    .expect("a picture of a size that is pressed");
            }
        }
        scratch.settle(volume);
        // As `app/paint_carry.rs` does after an event's stamps.
        let reach = Vec3::splat(*radius);
        let (lo, hi) = volume.voxel_bounds(stamp.centre - reach, stamp.centre + reach);
        volume.carry_paint_onto_new_surface(lo, hi);
        volume.take_dirty(&mut Vec::new());
    }
}

/// A Move on the layered body, every layer of which it takes along.
struct Moving {
    volume: Volume,
    scratch: BrushScratch,
    gesture: MoveStroke,
    brush: Brush,
}

impl Moving {
    fn begun(radius: f32) -> Self {
        let mut volume = sample(Shape::Bumpy, Coat::Layered);
        volume.begin_stroke();
        let brush = Brush { kind: BrushKind::Move, radius, strength: 1.0, ..Brush::default() };
        Self { volume, scratch: BrushScratch::new(), gesture: MoveStroke::new(), brush }
    }

    fn press(&mut self) {
        let (field, at) = (self.scratch.settle(&mut self.volume), Shape::Bumpy.stamp(0.0).centre);
        self.gesture.begin(field, &self.brush, at, Symmetry::default(), Vec3::ZERO);
    }

    /// Out of the surface and along it, to this share of what a lock carries.
    fn drag(&mut self, share: f32) {
        let way = Vec3::new(1.0, 1.0, 0.0).normalize() * self.brush.max_drag(VOXEL);
        let to = Shape::Bumpy.stamp(0.0).centre + way * share;
        self.gesture.drag_to(self.scratch.settle(&mut self.volume), to, 1.0);
        self.volume.take_dirty(&mut Vec::new());
    }

    fn release(&mut self) {
        self.gesture.carry_paint(self.scratch.settle(&mut self.volume));
        self.gesture.end(&mut self.volume);
        self.volume.take_dirty(&mut Vec::new());
    }
}

pub(super) fn cases() -> Vec<Case> {
    let [small, large, _] = RADII;
    let classic = |kind| {
        move |voxels: f32| {
            let radius = voxels * VOXEL;
            Lays::Classic(Brush { kind, radius, strength: 0.5, ..Brush::default() })
        }
    };
    let builds_up = |actions| move |voxels| Lays::BuildsUp(brush(actions, voxels));
    let polish = Actions { smooth: 0.5, level: 0.5, ..Actions::default() };
    let layer = |voxels| Lays::OneLayer(brush(Actions::DRAW, voxels));
    let strips =
        |voxels| Lays::OneLayer(Compound { strength: 0.3, ..brush(Actions::CLAY, voxels) });
    let picture = |voxels| Lays::Picture(voxels * VOXEL);

    let stamps: [(&str, OfSize, Coat, usize, f32); 13] = [
        // A first stamp of it, and of Ridge, is `action/pinch`: one loop.
        ("crease", &builds_up(Actions::CREASE), Coat::Bare, BEFORE, large),
        ("polish", &builds_up(polish), Coat::Bare, BEFORE, large),
        ("clay", &classic(BrushKind::Clay), Coat::Bare, 0, large),
        ("clay", &classic(BrushKind::Clay), Coat::Bare, BEFORE, large),
        ("layer", &layer, Coat::Bare, BEFORE, small),
        ("layer", &layer, Coat::Bare, 0, large),
        ("layer", &layer, Coat::Bare, BEFORE, large),
        ("strips", &strips, Coat::Layered, BEFORE, small),
        ("strips", &strips, Coat::Layered, 0, large),
        ("strips", &strips, Coat::Layered, BEFORE, large),
        ("inflate", &classic(BrushKind::Inflate), Coat::Layered, BEFORE, large),
        ("picture", &picture, Coat::Bare, 0, large),
        ("picture", &picture, Coat::Bare, BEFORE, large),
    ];
    let mut cases = Vec::new();
    for (name, lays, coat, before, voxels) in stamps {
        let (lays, when) = (lays(voxels), if before == 0 { "first" } else { "later" });
        cases.push(Case::new(
            format!("brush/{name}/{when}/{}/{voxels}", coat.name()),
            move || {
                let mut stroke = Stroke::begun(lays, coat, voxels * VOXEL);
                (0..before).for_each(|index| stroke.stamp(index));
                stroke
            },
            move |stroke| stroke.stamp(before),
        ));
    }

    let moving = move || Moving::begun(large * VOXEL);
    let pressed = move || {
        let mut moving = moving();
        moving.press();
        moving.drag(0.5);
        moving
    };
    let name = |step| format!("brush/move/{step}/layered/{large}");
    cases.extend([
        Case::new(name("press"), moving, Moving::press),
        // Of a gesture under way, which is nearly every event of one.
        Case::new(name("drag"), pressed, |moving| moving.drag(0.9)),
        Case::new(name("release"), pressed, Moving::release),
    ]);
    cases
}
