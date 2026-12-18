// SPDX-License-Identifier: AGPL-3.0-only

//! The classic path: one stamp of one of the six brushes, and its
//! mirrors, over the bricks its box touches.

use contracts::debug_requires;
use glam::{IVec3, Vec3};

#[cfg(test)]
use super::MoveStroke;
use super::{
    Brush, BrushDirection, BrushKind, BrushScratch, CLAY_OFFSET, MAX_STAMP_VOXELS,
    PINCH_PULL_VOXELS, STAMP_FRACTION_OF_RADIUS, Skipping, Stamp, Symmetry, admit,
    blend_toward_plane_clamps_back, build_up, compound, reach, runs,
};
use crate::brick::{INSIDE, OUTSIDE};
use crate::mask::PROTECTED;
use crate::pattern::Prepared;
use crate::volume::{BrickPreview, BrickVerdict, Volume};

impl Brush {
    /// Apply one stamp, plus its mirrors when symmetry is on.
    ///
    /// `centre` is the point the enabled mirror planes pass through. See
    /// [`Symmetry`] for why it is threaded through as a parameter and why every
    /// caller passes the lattice origin today.
    #[debug_requires(self.kind.stamps(), "Move is a MoveStroke and Paint a PaintStroke, not stamps")]
    pub fn apply_symmetric(
        &self,
        volume: &mut Volume,
        stamp: &Stamp,
        symmetry: Symmetry,
        centre: Vec3,
        scratch: &mut BrushScratch,
    ) {
        self.apply(volume, stamp, scratch);
        if symmetry.is_off() {
            return;
        }
        let mut twins = [*stamp; Symmetry::MAX_MIRRORS];
        let count = symmetry.mirrors(stamp, centre, &mut twins);
        for twin in &twins[..count] {
            self.apply(volume, twin, scratch);
        }
    }

    /// Whether this brush reads the field anywhere other than the voxel it is
    /// writing, and therefore needs a snapshot taken before the edit.
    ///
    /// Three of the seven do: draw and pinch resample through
    /// [`FieldRegion::sample`], and smooth averages its neighbours. The rest
    /// compute a new value from the old one and a plane, and never look at the
    /// copy at all.
    ///
    /// Taking the snapshot regardless was costing them a great deal. It is a
    /// straight copy of the read box, which at an 80 voxel radius is 15.9 MB,
    /// measured at **0.95 ms of Clay's 2.21 ms total** -- forty five percent of
    /// the brush's cost spent copying memory nothing would read.
    ///
    /// `reads_the_field_elsewhere_is_honest` pins this against drift: it runs
    /// every brush that answers `false` against a deliberately poisoned region
    /// and requires an identical field, so adding a `region` read to one of
    /// them without updating this fails loudly rather than silently sampling
    /// stale data.
    ///
    /// [`FieldRegion::sample`]: crate::region::FieldRegion::sample
    fn reads_the_field(&self) -> bool {
        match self.kind {
            BrushKind::Draw | BrushKind::Pinch | BrushKind::Smooth => true,
            // Move and Paint never reach this path: Move is a gesture of its
            // own (`MoveStroke`), and Paint has no field work.
            BrushKind::Clay
            | BrushKind::Flatten
            | BrushKind::Inflate
            | BrushKind::Move
            | BrushKind::Paint => false,
        }
    }

    /// How far past its own radius one stamp reads the field, in world units.
    ///
    /// The brushes that warp the domain resample from `position - shift`
    /// rather than reading the voxel they are writing, and nothing about the
    /// radius covers that shift. This is the bound on it: the shift is the
    /// per-stamp displacement scaled by a weight that never exceeds `gain`, so
    /// `gain * displacement` bounds it whatever the falloff curve does in
    /// between.
    ///
    /// Deliberately a crude bound rather than a tight one. The tight bound
    /// depends on the maximum slope of the falloff curve, on
    /// [`STAMP_FRACTION_OF_RADIUS`] and on the snapshot's padding all at once,
    /// and a bound that three unrelated constants have to agree on is a bound
    /// that breaks the first time one of them moves. This one costs at most a
    /// voxel of extra snapshot and cannot break that way.
    ///
    /// Move is absent because it never reaches this code: [`MoveStroke`] works
    /// out its own boxes, and the cap on its drag is what lets the box it reads
    /// and the box it writes be the same one.
    ///
    /// The value brushes read only the voxel they write, or its immediate
    /// neighbours, which the snapshot's padding already covers.
    ///
    /// [`MoveStroke`]: super::MoveStroke
    fn read_reach(&self, voxel_size: f32, gain: f32, displacement: f32) -> f32 {
        let voxels = match self.kind {
            BrushKind::Draw => gain * displacement,
            BrushKind::Pinch => gain * PINCH_PULL_VOXELS,
            BrushKind::Move
            | BrushKind::Clay
            | BrushKind::Smooth
            | BrushKind::Inflate
            | BrushKind::Flatten
            | BrushKind::Paint => 0.0,
        };
        voxels * voxel_size
    }

    /// Whether one stamp provably leaves a region alone, given that the region
    /// and everything the stamp can read around it already hold the single
    /// value `value` at every voxel.
    ///
    /// This is what lets a large brush ignore the deep interior and the far
    /// exterior, which between them are most of its box: a 20 mm brush at a
    /// quarter millimetre voxel spans four million voxels and only a shell a
    /// few voxels thick around the surface carries anything it can act on.
    ///
    /// It is a claim about the arithmetic in [`Brush::apply`] and it has to
    /// stay true of it. `every_brush_skips_only_what_it_would_not_have_changed`
    /// runs every brush both ways and compares the field bit for bit, so a
    /// wrong answer here fails a test rather than showing up as a quiet dent in
    /// somebody's model.
    fn leaves_constant_alone(&self, value: f32, direction: BrushDirection) -> bool {
        // A floor rather than a necessity. Every brush below that answers yes
        // would in fact leave any constant alone, saturated or not, and a
        // uniform brick part way through the band can exist -- a tile that an
        // edit clipped but never reached is put back exactly as it was. But a
        // constant mid band value means a flat patch of real surface, which is
        // where a brush is supposed to be doing something, and a claim that
        // holds only for the two ends of the band is a much easier one for the
        // next brush to keep. Removing this line does not break anything
        // today; keeping it means it cannot.
        if value != INSIDE && value != OUTSIDE {
            return false;
        }
        match self.kind {
            // Resampling a constant field gives the constant back, whatever the
            // weight and wherever it reads from, provided everything it can
            // read is covered by the halo -- which is what `apply` declares.
            BrushKind::Draw | BrushKind::Pinch | BrushKind::Move => true,
            // The mean of six equal values is that value, so the blend has
            // nothing to blend toward.
            BrushKind::Smooth => true,
            // Writes nothing to the field anywhere, so it leaves every constant
            // alone. Never asked: `stamp` returns before the planner runs.
            BrushKind::Paint => true,
            // Adding a constant offset lands back on the clamp it started at,
            // but only in the direction the clamp is already holding: inflating
            // outward cannot make solid interior any more solid, and carving
            // cannot make empty space any emptier.
            BrushKind::Inflate => match direction {
                BrushDirection::Add => value == INSIDE,
                BrushDirection::Subtract => value == OUTSIDE,
            },
            // Both blend toward a plane, and the plane's own value varies
            // across the region. Far enough behind it the blend does clamp
            // straight back, but proving that needs the region's box and the
            // plane together, and neither of them is the expensive case: these
            // two are the cheapest brushes there are. They get the radius
            // culling and nothing more.
            BrushKind::Clay | BrushKind::Flatten => false,
        }
    }

    /// Apply one stamp.
    ///
    /// Work is proportional to the brush volume, never to the size of the
    /// model.
    #[debug_requires(self.kind.stamps(), "Move is a MoveStroke and Paint a PaintStroke, not stamps")]
    pub fn apply(&self, volume: &mut Volume, stamp: &Stamp, scratch: &mut BrushScratch) {
        self.stamp(volume, stamp, scratch, Skipping::On);
    }

    /// One stamp, with the option of visiting every brick of the box whether it
    /// can change or not.
    ///
    /// The two are meant to produce identical fields and identical undo
    /// entries, and `skipping_leaves_the_same_field_and_the_same_undo_entry`
    /// is what holds them to it. Nothing outside that test asks for
    /// [`Skipping::Off`]: it exists so the optimisation has something honest to
    /// be compared against.
    fn stamp(
        &self,
        volume: &mut Volume,
        stamp: &Stamp,
        scratch: &mut BrushScratch,
        skipping: Skipping,
    ) {
        if self.radius <= 0.0 || self.strength <= 0.0 || stamp.pressure <= 0.0 {
            return;
        }
        // A frame's kept stamps of Smooth have their wider move made before
        // any other stamp writes the field (Shift let go of in a frame), and
        // when a group of them is full: the stamp is then the first of a
        // frame, made whole. See `brush/reach/frame.rs`.
        let kept = self.kind == BrushKind::Smooth && scratch.reach.frame.on;
        if !(kept && scratch.reach.frame.begun && !scratch.reach.frame.full()) {
            scratch.finish_frame(volume);
        }
        // A stamp of Smooth, whose writes the copy outlives.
        scratch.reach.smoothing = self.kind == BrushKind::Smooth;

        // Move is a gesture and not a stamp, and its path is `MoveStroke`;
        // Paint has no field work, and its stroke is the caller's to lay. The
        // public doors require a brush that stamps; this is what the release
        // build does if one is sent here all the same.
        if !self.kind.stamps() {
            return;
        }

        let voxel_size = volume.voxel_size();
        let inverse_radius = 1.0 / self.radius;
        let gain = self.strength * stamp.pressure;
        // Displacement at full weight, in voxels, capped so one stamp can never
        // saturate the narrow band. See MAX_STAMP_VOXELS.
        let displacement =
            (self.radius / voxel_size * STAMP_FRACTION_OF_RADIUS).min(MAX_STAMP_VOXELS);
        let field_sign = stamp.direction.field_sign();

        // Two boxes, not one. The box being written is the brush's own reach.
        // The box being read is that grown by however far the warp resamples
        // from, which for the brushes that only read the voxel they write is
        // not at all. Reading and writing the same box is correct for those and
        // silently wrong for the rest -- see the module docs.
        let extent = Vec3::splat(self.radius);
        let (lo, hi) = volume.voxel_bounds(stamp.centre - extent, stamp.centre + extent);
        let read_extent = extent + Vec3::splat(self.read_reach(voxel_size, gain, displacement));
        let (read_lo, read_hi) =
            volume.voxel_bounds(stamp.centre - read_extent, stamp.centre + read_extent);

        // Smooth reaches further than its six neighbours, the further the
        // bigger the brush, whatever its strength. Made ready from the field
        // before the stamp, as the snapshot is. See `brush/reach.rs`.
        let further = match self.kind {
            // Or, where the caller ends its frames, the old stamp, kept for
            // its wider move at the frame's end: every stamp of a frame but
            // its first, which is made whole. See `brush/reach/frame.rs`.
            BrushKind::Smooth if scratch.reach.frame.on && scratch.reach.frame.begun => {
                let pattern = if self.pattern.is_off() {
                    Prepared::OFF
                } else {
                    self.pattern.prepare(voxel_size, stamp.normal, stamp.tangent)
                };
                scratch.reach.defer(
                    volume,
                    stamp.centre,
                    self.radius,
                    gain,
                    displacement,
                    self.falloff,
                    pattern,
                );
                None
            }
            BrushKind::Smooth => {
                scratch.reach.frame.begun = true;
                reach::Further::of(
                    volume,
                    stamp.centre,
                    self.radius,
                    gain,
                    displacement,
                    &mut scratch.reach,
                )
            }
            _ => None,
        };

        // Only the resampling brushes need the copy. See `reads_the_field`.
        if self.reads_the_field() {
            volume.snapshot(read_lo, read_hi, &mut scratch.region);
        }
        let region = &scratch.region;

        // Reference plane for clay and flatten, in world space. Clay holds it
        // just outside the surface so material builds up to it, as far as
        // the strength says and no further than a stamp may move the surface:
        // see `brush/build_up.rs`.
        let plane_point = match self.kind {
            BrushKind::Clay => {
                let held = build_up::plane_height(self.radius, CLAY_OFFSET, gain, voxel_size);
                stamp.centre + stamp.normal * (held * stamp.direction.outward_sign())
            }
            _ => stamp.centre,
        };

        // Resolved once per stamp rather than per voxel: the projection axes
        // and the reciprocal scale do not vary inside one stamp.
        let pattern = if self.pattern.is_off() {
            Prepared::OFF
        } else {
            self.pattern.prepare(voxel_size, stamp.normal, stamp.tangent)
        };

        let kind = self.kind;
        let falloff = self.falloff;
        let centre = stamp.centre;
        let stroke_normal = stamp.normal;
        let direction = stamp.direction;

        // Which of that box can actually change. Without this a large brush
        // pays for its whole bounding cube: the corners the ball never reaches,
        // and the deep interior and far exterior that are already saturated at
        // one value. Both are far bigger than the shell of surface the stamp is
        // really working on.
        //
        // How far past the voxel it is writing the stamp reads, which is what
        // the volume resolves the constant regions against. It comes from the
        // same `read_reach` the snapshot is sized with, so a brush that starts
        // resampling from further away widens both together.
        let read_voxels = (self.read_reach(voxel_size, gain, displacement) / voxel_size).ceil()
            as i32
            // The trilinear tap lands one voxel past wherever the warp reads,
            // and the value brushes that warp nothing still read their six
            // axis neighbours.
            + 1;
        let radius = self.radius;
        let decide = |preview: &BrickPreview| {
            if skipping == Skipping::Off {
                return BrickVerdict::Whole;
            }
            // Nothing here may be written at all, and unlike every other skip
            // in this function that needs no reasoning about neighbours: the
            // mask kills the write rather than the read. Resolved protection,
            // so this fires on a Mask All rather than in spite of one.
            if preview.mask == Some(PROTECTED) {
                return BrickVerdict::Skip;
            }
            // A voxel further from the centre than the radius gets its own
            // value back, so a brick the ball misses cannot change. Grown by a
            // voxel so this is a bound on the per voxel test rather than a race
            // with the last bit of its rounding.
            let slack = Vec3::splat(voxel_size);
            let box_min = preview.lo.as_vec3() * voxel_size - slack;
            let box_max = preview.hi.as_vec3() * voxel_size + slack;
            if centre.clamp(box_min, box_max).distance(centre) >= radius {
                return BrickVerdict::Skip;
            }
            match preview.uniform {
                Some(value) if self.leaves_constant_alone(value, direction) => {
                    BrickVerdict::OnlyNearDifferentNeighbours
                }
                // The two that blend toward a plane, which the claim above
                // cannot make because the target varies across the brick.
                // Here the brick's own box is in hand, so the target's range
                // over it can be worked out and the claim made properly. See
                // `blend_toward_plane_clamps_back`.
                Some(value)
                    if matches!(kind, BrushKind::Clay | BrushKind::Flatten)
                        && blend_toward_plane_clamps_back(
                            value,
                            box_min,
                            box_max,
                            plane_point,
                            stroke_normal,
                            voxel_size,
                        ) =>
                {
                    // Not `OnlyNearDifferentNeighbours`: these two read the
                    // voxel they write and nothing else, so there is no
                    // neighbour that could reach in, and the whole box is
                    // provably left alone rather than all but a rim of it.
                    BrickVerdict::Skip
                }
                _ => BrickVerdict::Whole,
            }
        };

        // Squared, so the voxels outside the brush never pay for a square root.
        // The box handed to `edit_voxels_where` is a CUBE and the brush is a
        // SPHERE, so a little under half of everything visited is outside the
        // radius and exists only to be rejected -- and `Vec3::distance` is a
        // `sqrt` each time. Comparing squares rejects them with a dot product
        // and a compare, and the root is then taken only for the voxels that
        // are actually going to be written.
        let radius_squared = self.radius * self.radius;

        // What `decide` says of a brick that holds one value, said of a
        // voxel: wherever everything this stamp can read holds one end of the
        // band, and this brush leaves that end alone, the voxel is not
        // visited. See `volume/settled.rs`.
        let settled = match skipping {
            // And outside the brush's ball nothing changes, which the edit
            // below begins by asking of every voxel it is given.
            Skipping::On => crate::Settled::ends(
                self.leaves_constant_alone(INSIDE, direction),
                self.leaves_constant_alone(OUTSIDE, direction),
            )
            .inside_ball(centre, self.radius),
            Skipping::Off => crate::Settled::NONE,
        };

        // Every brush here is offered runs of voxels, where it can take
        // them: with no pattern, and with the shortcuts on, so that with
        // them off every voxel still goes through the closure below and the
        // two can be compared. The run is the studio's kernel doing the one
        // action this brush is, which `compound.rs` holds to the closure
        // below bit for bit. See `brush/runs.rs`.
        let run = compound::Actions::of(kind)
            .filter(|_| skipping == Skipping::On && pattern.is_off())
            .map(|actions| runs::Kernel {
                centre,
                radius_squared,
                inverse_radius,
                slope: compound::Profile::of(falloff).slope(),
                gain,
                displacement,
                direction,
                normal: stroke_normal,
                actions,
                // Upstream's Pinch spreads under the invert key.
                pinch_turn: direction.outward_sign(),
                // Only a gather asks which way the stroke is going.
                along: None,
                plane_point,
                region,
                further: further.as_ref(),
            });

        volume.edit_voxels_by_runs(
            lo,
            hi,
            read_voxels,
            true,
            settled,
            decide,
            runs::Edit {
                run,
                voxel: |voxel: IVec3, position: Vec3, value: f32, free: f32| {
                    let offset = position - centre;
                    if offset.length_squared() >= radius_squared {
                        return value;
                    }
                    let distance = offset.length() * inverse_radius;
                    let shaped = falloff.weight(distance) * gain;
                    if shaped <= 0.0 {
                        return value;
                    }
                    // The pattern is one extra multiply, and the mask a second, and
                    // both are evaluated only for voxels the falloff has not already
                    // zeroed. Both stay in 0..=1, so the product does too and the
                    // blending brushes below keep a legal lerp factor -- which is what
                    // makes smooth, flatten and clay converge on their target instead
                    // of extrapolating away from it.
                    //
                    // **Kept apart from the mask, because two brushes cannot fold it
                    // in.** See the `Flatten` and `Clay` arms: their target is a
                    // plane distance that can be far outside the narrow band, and
                    // scaling the lerp factor by the mask does not scale the RESULT
                    // when both the masked and the unmasked blend overshoot the band
                    // and clamp to the same edge. Everything else here is either a
                    // displacement, where a factor on the weight is a factor on the
                    // move, or blends toward a target already in band.
                    let patterned = shaped * pattern.weight(position);
                    if patterned <= 0.0 || free <= 0.0 {
                        return value;
                    }
                    let weight = patterned * free;

                    match kind {
                        BrushKind::Inflate => value + field_sign * weight * displacement,

                        BrushKind::Draw => {
                            // Translate the field along the stroke normal, which slides
                            // this patch of surface out from under the cursor.
                            //
                            // The tempting version, weighting an offset by how much the
                            // local gradient faces the stroke, does not survive a
                            // stroke: wherever the field is flat or saturated that
                            // gradient is noise, and multiplying a displacement by it
                            // turns the noise into geometry. A resample cannot
                            // introduce detail that was not already there.
                            let shift = stroke_normal
                                * (weight * displacement * voxel_size * direction.outward_sign());
                            region.sample((position - shift) / voxel_size)
                        }

                        BrushKind::Smooth => match &further {
                            // Reaching further. See `brush/reach.rs`.
                            Some(further) => {
                                further.write(region, voxel, value, value, patterned, free)
                            }
                            None => {
                                let average = region.neighbour_average(voxel);
                                value + (average - value) * weight
                            }
                        },

                        BrushKind::Pinch => {
                            // Read the field from slightly closer to the brush axis,
                            // which drags the surface sideways and squeezes whatever
                            // ridge runs through the brush into a crease.
                            //
                            // The obvious alternative, an unsharp mask on the values,
                            // looks the same for one stamp and then compounds: it is a
                            // high pass filter with gain above 1, so across a stroke it
                            // amplifies its own rounding error into a crust. Warping
                            // the domain only ever resamples what is already there.
                            let to_centre = centre - position;
                            // Along the surface only. Pulling along the normal as well
                            // would make pinch quietly double as inflate.
                            let lateral = to_centre - stroke_normal * to_centre.dot(stroke_normal);
                            let Some(direction_to_axis) = lateral.try_normalize() else {
                                return value;
                            };
                            let spread = match direction {
                                BrushDirection::Add => 1.0,
                                BrushDirection::Subtract => -1.0,
                            };
                            let pull = direction_to_axis
                                * (weight * PINCH_PULL_VOXELS * voxel_size * spread);
                            region.sample((position + pull) / voxel_size)
                        }

                        // **The mask is applied to the RESULT, not to the lerp
                        // factor, and this is the one brush family where that
                        // distinction has teeth.**
                        //
                        // `plane` is the signed distance to the stroke's reference
                        // plane in voxels and is unbounded -- a voxel at the rim of a
                        // wide brush on a curved surface is tens of voxels from it.
                        // Folding the mask into `weight` then means the masked blend
                        // overshoots the narrow band just as the unmasked one does,
                        // and `edit_voxels_where`'s clamp puts both on the same edge:
                        // a half protected voxel was carved exactly as hard as an
                        // unprotected one. Measured before this changed: 505 of
                        // 15,536 moved Flatten voxels and 2,783 of 28,444 Clay voxels
                        // took the full unmasked effect through half protection.
                        //
                        // So the unmasked result is computed first and clamped to
                        // what the field can actually hold, and the mask then chooses
                        // a point between the voxel's own value and that. Both ends
                        // are in band, so the result is too.
                        //
                        // **Unmasked is bit-identical**, which is what made this
                        // safe to change in a shipped brush: an unmasked edit resolves
                        // `free` to exactly 1.0 through `Freedom::OPEN`, so `weight`
                        // was already `patterned`, and the `free >= 1.0` arm returns
                        // the clamped value the caller's own clamp produced anyway.
                        BrushKind::Flatten => {
                            let plane = (position - plane_point).dot(stroke_normal) / voxel_size;
                            let target =
                                (value + (plane - value) * patterned).clamp(INSIDE, OUTSIDE);
                            admit(value, target, free)
                        }

                        BrushKind::Move => {
                            // Unreachable: `stamp` returns before any of this, because
                            // a gesture is not a stamp.
                            value
                        }

                        BrushKind::Paint => {
                            // Unreachable: `stamp` returns before any of this, because
                            // paint writes no field value.
                            value
                        }

                        // The same shape as `Flatten` above, and the same reason.
                        BrushKind::Clay => {
                            let plane = (position - plane_point).dot(stroke_normal) / voxel_size;
                            let blended = value + (plane - value) * patterned;
                            // Keep only the half of the operation that moves material
                            // the way the user asked for. Without this, clay carves
                            // away any bump standing above its plane.
                            //
                            // Applied to the UNMASKED blend, before the mask admits
                            // a fraction of it. The other order would let the mask
                            // pull a voxel back across `value` and turn the direction
                            // guard into the thing it was guarding against.
                            let kept = match direction {
                                BrushDirection::Add => blended.min(value),
                                BrushDirection::Subtract => blended.max(value),
                            };
                            admit(value, kept.clamp(INSIDE, OUTSIDE), free)
                        }
                    }
                },
            },
        );
        // The kept copy may serve the next stamp. See `brush/reach.rs`.
        scratch.reach.stamped(volume);
    }
}

#[cfg(test)]
impl Brush {
    /// One stamp of any brush, for the tests that run every kind: Move as a
    /// whole gesture of its own [`MoveStroke`], pressed at the stamp's centre
    /// and dragged by `stamp.tangent` in one pointer event, and every other
    /// kind through [`Brush::apply`]. A tangent of zero drags nothing, as a
    /// gesture that has not moved does not.
    pub(crate) fn stamp_or_drag(
        &self,
        volume: &mut Volume,
        stamp: &Stamp,
        scratch: &mut BrushScratch,
    ) {
        self.stamp_or_drag_where(volume, stamp, scratch, Skipping::On);
    }

    fn stamp_or_drag_where(
        &self,
        volume: &mut Volume,
        stamp: &Stamp,
        scratch: &mut BrushScratch,
        skipping: Skipping,
    ) {
        if self.kind != BrushKind::Move {
            self.stamp(volume, stamp, scratch, skipping);
            return;
        }
        if stamp.tangent == Vec3::ZERO {
            return;
        }
        let mut gesture = MoveStroke::new();
        gesture.begin(volume, self, stamp.centre, Symmetry::OFF, Vec3::ZERO);
        gesture.drag_to_where(volume, stamp.centre + stamp.tangent, stamp.pressure, skipping);
        gesture.end();
    }
}

#[cfg(test)]
#[path = "classic_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "snapshot_tests.rs"]
mod snapshot_tests;

#[cfg(test)]
#[path = "skipping_tests.rs"]
mod skipping_tests;
