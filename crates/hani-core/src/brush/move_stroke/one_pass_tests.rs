// SPDX-License-Identifier: AGPL-3.0-only

//! A Move writes the field, the mask and the paint in one pass, from one
//! source a voxel (issue 860). Held here to a pass over each, every voxel of
//! the box visited and every anchor asked about each: the same three grids to
//! the bit, the same bricks marked and the same entry for undo.

use glam::{IVec3, Vec3};
use proptest::prelude::*;

use super::super::compound::{Profile, Shape};
use super::super::move_grids_tests::{Masking, body, drifted, grip, masking};
use super::super::{Brush, BrushKind, BrushScratch, MirrorAxis, Symmetry};
use super::MoveStroke;
use crate::Volume;
use crate::brick::BrickCoord;
use crate::mask::{PROTECTED, free};
use crate::testing::{same_bricks_and_field, same_grids, same_mask};

impl MoveStroke {
    /// [`MoveStroke::drag_to`], a grid at a time.
    fn drag_by_passes(&mut self, volume: &mut Volume, to: Vec3) {
        let voxel_size = volume.voxel_size();
        if !self.takes_up(to, 1.0, voxel_size) {
            return;
        }
        for (anchor, locked) in self.anchors.iter().zip(&self.locked) {
            let shift = |voxel: IVec3, position: Vec3| {
                let free = if locked.masked { free(locked.mask.get(voxel) as u8) } else { 1.0 };
                self.summed(position).filter(|_| free > 0.0).map(|whole| whole * free)
            };
            volume.edit_voxels(anchor.lo, anchor.hi, |voxel, position, value| {
                shift(voxel, position)
                    .map_or(value, |shift| locked.field.sample((position - shift) / voxel_size))
            });
            if locked.masked {
                volume.edit_mask(anchor.lo, anchor.hi, |voxel, position, held| {
                    shift(voxel, position).map_or(held, |shift| {
                        let read = locked.mask.sample((position - shift) / voxel_size);
                        read.clamp(0.0, PROTECTED as f32).round() as u8
                    })
                });
            }
            if locked.coloured {
                volume.edit_each_layer(|volume, layer| {
                    let rgba = &locked.rgba[layer];
                    volume.edit_paint(
                        anchor.lo,
                        anchor.hi,
                        |voxel, position, held, _| match shift(voxel, position) {
                            None => held,
                            Some(Vec3::ZERO) => rgba.get(voxel),
                            Some(shift) => {
                                let from = (position - shift) / voxel_size;
                                rgba.get(locked.drift.source(from).0)
                            }
                        },
                    );
                });
            }
        }
    }

    /// The displacement at `position`, every anchor asked.
    pub(super) fn summed(&self, position: Vec3) -> Option<Vec3> {
        let near = 1.0 / self.brush.radius;
        let share = |origin: Vec3| self.slope.weight(position.distance(origin) * near);
        if let [only] = &*self.anchors {
            let weight = share(only.origin);
            return (weight > 0.0).then(|| self.applied * weight);
        }
        let mut total = Vec3::ZERO;
        let mut reached = false;
        for anchor in &self.anchors {
            let weight = share(anchor.origin);
            if weight > 0.0 {
                total += anchor.flip * self.applied * weight;
                reached = true;
            }
        }
        reached.then(|| total.clamp_length_max(self.max_drag))
    }
}

/// One gesture: where it is gripped, and where it goes in its first lock and
/// in the one after it.
#[derive(Clone, Debug)]
struct Gesture {
    at: Vec3,
    first: [Vec3; 2],
    second: Vec3,
}

fn gesture() -> impl Strategy<Value = Gesture> {
    let way = || prop::array::uniform3(-20.0_f32..20.0).prop_map(Vec3::from_array);
    let back = prop_oneof![Just(0.0_f32), 0.0_f32..0.6, Just(1.0_f32)];
    (grip(), way(), back, way()).prop_map(|(at, out, back, second)| Gesture {
        at,
        first: [out, out * back],
        second,
    })
}

/// Off, one mirror, all three, and copies round an axis, about the ball's
/// middle or beside it: with the grips about the ball, brushes that overlap
/// and brushes that do not.
fn symmetry() -> impl Strategy<Value = (Symmetry, Vec3)> {
    let mirrored = Symmetry::OFF.with_axis(MirrorAxis::X, true);
    let all = mirrored.with_axis(MirrorAxis::Y, true).with_axis(MirrorAxis::Z, true);
    let which = prop_oneof![
        Just(Symmetry::OFF),
        Just(mirrored),
        Just(all),
        Just(Symmetry::OFF.with_radial(8, MirrorAxis::Y)),
        Just(mirrored.with_radial(3, MirrorAxis::Z)),
    ];
    (which, prop::array::uniform3(-3.0_f32..3.0))
        .prop_map(|(symmetry, off)| (symmetry, Vec3::splat(48.0) + Vec3::from_array(off)))
}

/// The two ways of one body, taken through the same steps.
struct Ways {
    volumes: [Volume; 2],
    strokes: [MoveStroke; 2],
}

impl Ways {
    /// The two are the same, and marked the same since the last time.
    fn agree(&mut self, when: &str) -> Result<(), TestCaseError> {
        let [one, other] = &mut self.volumes;
        same_grids(one, other).map_err(|why| TestCaseError::fail(format!("{when}: {why}")))?;
        let marked = |volume: &mut Volume| {
            let mut marked = Vec::new();
            volume.take_dirty(&mut marked);
            marked.sort_unstable_by_key(|coord: &BrickCoord| coord.0.to_array());
            marked
        };
        prop_assert_eq!(marked(one), marked(other), "{}: the marks", when);
        Ok(())
    }

    /// One drag, each its own way. A grid that the one pass changed says that
    /// it is another than it was: what is kept beside it is told by that.
    fn drag(&mut self, to: Vec3) -> Result<(), TestCaseError> {
        let [one, other] = &mut self.volumes;
        let revisions = |volume: &Volume| {
            let layers = volume.layer_fields().iter().map(|layer| layer.revision()).collect();
            (volume.field_generation(), volume.mask().revision(), layers)
        };
        let before = one.duplicated(IVec3::ZERO);
        let (field, mask, layers): (_, _, Vec<_>) = revisions(one);
        self.strokes[0].drag_to(BrushScratch::new().settle(one), to, 1.0);
        self.strokes[1].drag_by_passes(other, to);
        let (new_field, new_mask, new_layers) = revisions(one);
        prop_assert!(
            new_field != field || same_bricks_and_field(&before, one),
            "the field's stood still"
        );
        prop_assert!(
            new_mask != mask || same_mask(before.mask(), one.mask()).is_ok(),
            "the mask's revision stood still"
        );
        for (index, (was, is)) in before.layer_fields().iter().zip(one.layer_fields()).enumerate() {
            let moved = new_layers[index] != layers[index];
            prop_assert!(moved || was.bricks() == is.bricks(), "layer {index}'s stood still");
        }
        Ok(())
    }

    /// One gesture, then undone, redone and undone again if `undone`.
    fn run(
        &mut self,
        brush: &Brush,
        profile: Profile,
        (symmetry, centre): (Symmetry, Vec3),
        gesture: &Gesture,
        undone: bool,
    ) -> Result<(), TestCaseError> {
        let at = gesture.at;
        for (volume, stroke) in self.volumes.iter_mut().zip(&mut self.strokes) {
            volume.begin_stroke();
            let mut scratch = BrushScratch::new();
            let volume = scratch.settle(volume);
            stroke.begin_shaped(volume, brush, profile, at, symmetry, centre);
        }
        for drag in gesture.first {
            self.drag(at + drag)?;
            self.agree("a drag")?;
        }
        let mut from = at;
        for (volume, stroke) in self.volumes.iter_mut().zip(&mut self.strokes) {
            let mut scratch = BrushScratch::new();
            stroke.carry_paint(scratch.settle(volume));
            let again = stroke.lock_again(scratch.settle(volume), brush, profile, brush.radius);
            from = again.expect("a lock to go on from");
        }
        self.agree("the next lock")?;
        self.drag(from + gesture.second)?;
        self.agree("a drag of the next lock")?;
        let mut edits = Vec::new();
        for (volume, stroke) in self.volumes.iter_mut().zip(&mut self.strokes) {
            stroke.carry_paint(BrushScratch::new().settle(volume));
            stroke.end(volume);
            edits.push(volume.end_stroke());
        }
        self.agree("the end")?;
        let sizes: Vec<_> = (edits.iter())
            .map(|edit| edit.as_ref().map(|e| (e.len(), e.mask_len(), e.paint_len(), e.bytes())))
            .collect();
        prop_assert_eq!(sizes[0], sizes[1], "what is recorded");
        for step in ["undone", "redone", "undone again"].iter().take(if undone { 3 } else { 2 }) {
            for (volume, edit) in self.volumes.iter_mut().zip(&mut edits) {
                *edit = edit.take().map(|edit| volume.apply_edit(edit));
            }
            self.agree(step)?;
        }
        Ok(())
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    /// For any mask, either way up, any symmetry, a brush flat to anywhere,
    /// and two gestures of two locks each, the first undone or not before the
    /// second is begun.
    #[test]
    fn one_pass_leaves_what_a_pass_for_each_grid_leaves(
        masking in masking(),
        inverted in any::<bool>(),
        painted in any::<bool>(),
        symmetry in symmetry(),
        radius in 6.0_f32..24.0,
        plateau in prop_oneof![Just(0.0_f32), Just(0.95_f32), 0.0_f32..0.95],
        gestures in prop::array::uniform2(gesture()),
        undone in any::<bool>(),
        earlier in prop::option::of(prop::array::uniform3(-3.0_f32..3.0)),
    ) {
        let brush = Brush { kind: BrushKind::Move, radius, strength: 1.0, ..Brush::default() };
        let mut start = if painted { body(masking, inverted) } else { unpainted(masking, inverted) };
        if let Some(earlier) = earlier {
            start = drifted(start, (&brush, gestures[0].at), Vec3::from_array(earlier));
        }
        let mut ways = Ways {
            volumes: std::array::from_fn(|_| start.duplicated(IVec3::ZERO)),
            strokes: Default::default(),
        };
        ways.volumes.iter_mut().for_each(|volume| { volume.take_dirty(&mut Vec::new()); });
        let profile = Profile { shape: Shape::Smooth, plateau };
        ways.run(&brush, profile, symmetry, &gestures[0], undone)?;
        ways.run(&brush, profile, symmetry, &gestures[1], false)?;
    }

    /// The warp of one anchor's box leaves out the anchors that reach nothing
    /// there, and moves every place in it, and near it, as the whole does.
    #[test]
    fn the_warp_of_a_box_is_the_whole_warp_in_it(
        symmetry in symmetry(),
        at in grip(),
        radius in 6.0_f32..24.0,
        drag in prop::array::uniform3(-20.0_f32..20.0),
        places in prop::collection::vec(prop::array::uniform3(0.0_f32..=1.0), 64),
    ) {
        let mut volume = Volume::new(0.5);
        let brush = Brush { kind: BrushKind::Move, radius, strength: 1.0, ..Brush::default() };
        let mut stroke = MoveStroke::new();
        let mut scratch = BrushScratch::new();
        stroke.begin(scratch.settle(&mut volume), &brush, at, symmetry.0, symmetry.1);
        stroke.applied = stroke.drag_of(at + Vec3::from_array(drag), 1.0).expect("a drag");
        let whole = stroke.warp(0.5);
        for anchor in &stroke.anchors {
            let warp = whole.over(anchor.lo, anchor.hi);
            // As far as the place is that a voxel's paint belongs.
            let (lo, hi) = ((anchor.lo - 4).as_vec3(), (anchor.hi + 4).as_vec3());
            // And as near as it goes to each anchor, which is where one that
            // only just reaches it would be missed.
            let nearest = stroke.anchors.iter().map(|one| one.origin.clamp(lo * 0.5, hi * 0.5));
            let anywhere = places.iter().map(|at| (lo + (hi - lo) * Vec3::from_array(*at)) * 0.5);
            for position in anywhere.chain(nearest) {
                let bits = |shift: Option<Vec3>| shift.map(|by| by.to_array().map(f32::to_bits));
                let (one, other) = (warp.displacement(position), stroke.summed(position));
                prop_assert_eq!(bits(one), bits(other), "at {}", position);
            }
        }
    }
}

/// [`body`] with no paint, which a Move then has no pass for.
fn unpainted(masking: Masking, inverted: bool) -> Volume {
    let mut volume = body(masking, inverted);
    volume.edit_each_layer(|volume, _| {
        volume.edit_paint(IVec3::ZERO, IVec3::splat(96), |_, _, _, _| [0; 4]);
        volume.paint_mut().collapse();
    });
    assert!(volume.layer_fields().iter().all(|layer| layer.is_empty()), "paint is left");
    volume
}

/// Of eight copies round an axis that keep apart, one is asked about in the
/// box of each: what the culling is for.
#[test]
fn copies_that_keep_apart_are_asked_about_one_at_a_time() {
    let mut volume = Volume::new(1.0);
    let brush = Brush { kind: BrushKind::Move, radius: 8.0, strength: 1.0, ..Brush::default() };
    let (symmetry, centre) = (Symmetry::OFF.with_radial(8, MirrorAxis::Y), Vec3::splat(48.0));
    let mut stroke = MoveStroke::new();
    let mut scratch = BrushScratch::new();
    let at = centre + Vec3::X * 40.0;
    stroke.begin(scratch.settle(&mut volume), &brush, at, symmetry, centre);
    assert_eq!(stroke.anchors.len(), 8);
    let whole = stroke.warp(1.0);
    for anchor in &stroke.anchors {
        assert_eq!(whole.over(anchor.lo, anchor.hi).pulls.len(), 1);
    }
}
