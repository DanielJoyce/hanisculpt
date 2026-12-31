// SPDX-License-Identifier: AGPL-3.0-only

//! Decals and stamps: a picture dabbed onto the model along the view, as a
//! waterslide decal or a rubber stamp is on a real one. Stage 5 of
//! `docs/PAINT-RACK.md`, section 6.
//!
//! A dab is a picture laid on a plane square to the view, through the point
//! aimed at, sized and turned, and carried along the view onto the surface
//! it meets: it wraps that surface, and stops where the surface turns away
//! or lies further back than the picture is wide.
//!
//! - A **decal** keeps its own colours, by the picture's own alpha.
//! - A **stamp** is a stencil in the paint in hand: dark is paint, light is
//!   none, and grey is part of it.
//! - A decal of a few flat colours is read as **slots**
//!   ([`super::decal_slots`]), each laid in the colour it is given and on
//!   the layer it is given, by [`Volume::dab_slots`].
//!
//! A dab is laid over the paint as it was before the stroke, and a voxel it
//! has stopped reaching is given that paint back: so the application can
//! dab again, larger or turned, at every move of the pointer while the
//! button is down, and what is left when it comes up is one dab. See
//! `app/decal.rs`.
//!
//! Under a symmetry a dab is several, the one aimed and its twins
//! ([`Dab::twins`]), laid together: a voxel that more than one reaches is
//! given to one of them (`Dab::holds`), and not laid one after the other,
//! which would have the last rub out the others where they meet (issue 448).

use glam::{IVec3, Vec2, Vec3};
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

use contracts::debug_requires;

use super::Finish;
use super::decal_slots::{SlotInk, Slots};
use super::field::{PaintField, Rgba, bricks_between};
use super::layers::Holds;
use super::stroke::{Mode, Pigment, laid};

use crate::brick::{BRICK_VOXELS, Brick, BrickCoord, brick_index};
use crate::brush::facing::speaks;
use crate::brush::{Flip, Twins};
use crate::mask::free;
use crate::volume::Volume;
use crate::volume::plan::{Visit, visits_of};

/// A picture: sRGB colour and straight alpha, row by row from the top.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<[u8; 4]>,
}

impl Picture {
    /// A picture whose pixel at (u, v), each 0..1 across and down from the
    /// top left, is `f(u, v)`.
    pub fn from_fn(width: usize, height: usize, f: impl Fn(f32, f32) -> [u8; 4]) -> Self {
        let mut rgba = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                let u = (x as f32 + 0.5) / width as f32;
                let v = (y as f32 + 0.5) / height as f32;
                rgba.push(f(u, v));
            }
        }
        Self { width, height, rgba }
    }

    /// The picture at (u, v), blended from the four pixels round it, as
    /// premultiplied linear-ish floats: colour times alpha, and alpha.
    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        if self.width == 0 || self.height == 0 {
            return [0.0; 4];
        }
        let x = (u * self.width as f32 - 0.5).clamp(0.0, (self.width - 1) as f32);
        let y = (v * self.height as f32 - 0.5).clamp(0.0, (self.height - 1) as f32);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let pixel = |x: usize, y: usize| {
            let [r, g, b, a] = self.rgba[y * self.width + x].map(f32::from);
            let a = a / 255.0;
            [r * a, g * a, b * a, a]
        };
        let (p00, p10, p01, p11) = (pixel(x0, y0), pixel(x1, y0), pixel(x0, y1), pixel(x1, y1));
        std::array::from_fn(|c| {
            let top = p00[c] + (p10[c] - p00[c]) * fx;
            let bottom = p01[c] + (p11[c] - p01[c]) * fx;
            top + (bottom - top) * fy
        })
    }

    /// How tall it is for each unit wide.
    fn aspect(&self) -> f32 {
        if self.width == 0 { 1.0 } else { self.height as f32 / self.width as f32 }
    }
}

/// Where a dab goes and how.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dab {
    /// The point of the surface aimed at.
    pub at: Vec3,
    /// The way the view looks, toward the surface.
    pub along: Vec3,
    /// The screen's right and up, square to `along`.
    pub right: Vec3,
    pub up: Vec3,
    /// How wide the picture is, world units.
    pub size: f32,
    /// How far it is turned, radians, anticlockwise on the screen.
    pub turn: f32,
    /// How much of its size its edge fades over, 0 for a hard edge, up to
    /// a half.
    pub soft: f32,
    pub paint: DabPaint,
}

/// What a dab lays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DabPaint {
    /// A decal, in the picture's own colours or its slots', this opaque.
    Own { opacity: f32 },
    /// A stamp, a stencil in this paint.
    Stamp(Pigment),
}

impl DabPaint {
    /// The picture's own colours, whole.
    pub const OWN: DabPaint = DabPaint::Own { opacity: 1.0 };

    /// What is laid in the picture's shape. Of the picture's own colours,
    /// all but the colour.
    fn pigment(self) -> Pigment {
        match self {
            DabPaint::Own { opacity } => Pigment { opacity, ..Pigment::PLAIN },
            DabPaint::Stamp(pigment) => pigment,
        }
    }
}

impl Dab {
    /// The dab and each of its copies under a symmetry, its own first and
    /// untouched. A copy across a plane is the mirror image of the picture,
    /// as a stroke's twin is of the stroke.
    pub fn twins(&self, twins: &Twins) -> Vec<Dab> {
        std::iter::once(*self)
            .chain(twins.copies().iter().map(|flip| self.carried(*flip)))
            .collect()
    }

    fn carried(&self, flip: Flip) -> Dab {
        Dab {
            at: flip.point(self.at),
            along: flip.direction(self.along),
            right: flip.direction(self.right),
            up: flip.direction(self.up),
            ..*self
        }
    }

    /// How firmly this dab holds a voxel its twins reach too, where it is
    /// `amount` strong at `uv`: by its strength, and between two as strong
    /// the nearer. Of the place on the picture alone, so that the two sides
    /// of a mirror decide alike and the seam is on the plane.
    fn holds(uv: Vec2, amount: f32) -> f32 {
        amount * (1.0 - uv.distance(Vec2::splat(0.5)))
    }

    /// [`Self::uv_of`] for `picture`.
    #[cfg(test)]
    fn uv(&self, picture: &Picture, offset: Vec3) -> Option<Vec2> {
        self.uv_of(picture.aspect(), offset)
    }

    /// Where on a picture `aspect` tall for each unit wide a point `offset`
    /// from the point aimed at is, (u, v), or `None` off it.
    fn uv_of(&self, aspect: f32, offset: Vec3) -> Option<Vec2> {
        let flat = Vec2::new(offset.dot(self.right), offset.dot(self.up));
        let (sin, cos) = (-self.turn).sin_cos();
        let turned = Vec2::new(flat.x * cos - flat.y * sin, flat.x * sin + flat.y * cos);
        let height = self.size * aspect;
        let u = turned.x / self.size + 0.5;
        let v = 0.5 - turned.y / height;
        ((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v)).then_some(Vec2::new(u, v))
    }

    /// How much of the picture an edge leaves, 0..=1.
    fn edge(&self, uv: Vec2) -> f32 {
        if self.soft <= 0.0 {
            return 1.0;
        }
        let nearest = uv.x.min(1.0 - uv.x).min(uv.y).min(1.0 - uv.y);
        (nearest / self.soft.min(0.5)).clamp(0.0, 1.0)
    }

    /// What a point of the picture at `uv` lays, and how much of it before
    /// the paint's opacity, where the surface faces the view `facing`
    /// squarely (0..=1): the stamp's colour, or the picture's.
    fn take(&self, picture: &Picture, uv: Vec2, facing: f32) -> ([u8; 3], f32) {
        let [r, g, b, a] = picture.sample(uv.x, uv.y);
        let edge = self.edge(uv) * facing;
        match self.paint {
            // Dark is paint: the picture's darkness, where it is not
            // see-through.
            DabPaint::Stamp(pigment) => {
                let light = if a > 0.0 {
                    (0.2126 * r + 0.7152 * g + 0.0722 * b) / (255.0 * a)
                } else {
                    1.0
                };
                (pigment.colour, (1.0 - light).clamp(0.0, 1.0) * a * edge)
            }
            DabPaint::Own { .. } => {
                let colour = if a > 0.0 {
                    [r / a, g / a, b / a].map(|c| c.round().clamp(0.0, 255.0) as u8)
                } else {
                    [0, 0, 0]
                };
                (colour, a * edge)
            }
        }
    }

    /// What a point of the picture at `uv` lays and how much of it, face
    /// on: what a preview of the dab draws there. See `app/decal.rs`.
    pub fn shows(&self, picture: &Picture, uv: Vec2) -> ([u8; 3], f32) {
        let (colour, amount) = self.take(picture, uv, 1.0);
        (colour, amount * self.opacity())
    }

    /// How opaque what it lays is, 0..=1.
    fn opacity(&self) -> f32 {
        self.paint.pigment().opacity.clamp(0.0, 1.0)
    }

    /// How much of the stamp's finish is seen at `uv` of the picture once it
    /// is stamped face on over a voxel of a Varnish layer that holds
    /// `before`, `free` of it past the mask. None where another finish keeps
    /// the voxel: a stencil's grey was drawn there as though it laid some
    /// (issue 509).
    pub fn shows_finish(&self, picture: &Picture, uv: Vec2, before: Rgba, free: f32) -> f32 {
        // Before the opacity, which `laid` weighs by.
        let (_, amount) = self.take(picture, uv, 1.0);
        let DabPaint::Stamp(stamp) = self.paint else {
            return 0.0;
        };
        if amount * free <= 0.0 {
            return 0.0;
        }
        if stamp.mode == Mode::Erase {
            return amount * free * self.opacity();
        }
        let after = laid(before, stamp, Holds::Finish, (amount * free).min(1.0));
        if Finish::held(after) == Some(stamp.finish) { f32::from(after[3]) / 255.0 } else { 0.0 }
    }

    /// [`Self::shows`] for a picture read as slots, each slot in its ink's
    /// colour: what the dab of [`Volume::dab_slots`] lays there over bare
    /// paint, face on.
    #[debug_requires(inks.len() >= slots.colours.len())]
    pub fn shows_slots(&self, slots: &Slots, inks: &[SlotInk], uv: Vec2) -> ([u8; 3], f32) {
        let weights = slots.sample(uv.x, uv.y);
        let shown = self.edge(uv) * self.opacity();
        let (mut sum, mut colour) = (0.0, [0.0_f32; 3]);
        for (weight, ink) in weights.iter().zip(inks) {
            sum += weight;
            for (channel, value) in colour.iter_mut().zip(ink.colour) {
                *channel += weight * f32::from(value);
            }
        }
        if sum <= 0.0 {
            return ([0, 0, 0], 0.0);
        }
        (colour.map(|c| (c / sum).round().clamp(0.0, 255.0) as u8), sum * shown)
    }

    /// The point `uv` of the picture on the plane through the point aimed
    /// at, square to the view: the inverse of `uv_of` on it.
    pub fn on_plane(&self, picture: &Picture, uv: Vec2) -> Vec3 {
        let height = self.size * picture.aspect();
        let turned = Vec2::new((uv.x - 0.5) * self.size, (0.5 - uv.y) * height);
        let (sin, cos) = self.turn.sin_cos();
        let flat = Vec2::new(turned.x * cos - turned.y * sin, turned.x * sin + turned.y * cos);
        self.at + self.right * flat.x + self.up * flat.y
    }

    /// The box of voxels it can reach with a picture `aspect` tall for each
    /// unit wide.
    fn reach_of(&self, aspect: f32, voxel_size: f32) -> (IVec3, IVec3) {
        let half = self.size * 0.5 * (1.0 + aspect).max(1.0);
        let lo = ((self.at - Vec3::splat(half)) / voxel_size).floor().as_ivec3();
        let hi = ((self.at + Vec3::splat(half)) / voxel_size).ceil().as_ivec3();
        (lo, hi)
    }
}

/// A dab that may reach a brick: the way it looks, a unit long, and the box
/// of voxels it can reach.
struct Reaching<'a> {
    dab: &'a Dab,
    along: Vec3,
    lo: IVec3,
    hi: IVec3,
}

/// The box round all that `dabs` can reach.
fn reach_of_all(dabs: &[Dab], aspect: f32, voxel_size: f32) -> (IVec3, IVec3) {
    dabs.iter()
        .map(|dab| dab.reach_of(aspect, voxel_size))
        .reduce(|(lo, hi), (from, to)| (lo.min(from), hi.max(to)))
        .unwrap_or((IVec3::ZERO, IVec3::ZERO))
}

/// What each voxel of a brick takes of a dab, one entry a voxel of the
/// brick: for a picture, a colour and how much; for one layer of a slotted
/// picture, a [`SlotTake`].
type BrickTakes<T> = Vec<T>;

/// What one layer of a slotted dab takes at a voxel: the colour, how much
/// of the picture it is there, and how much of the picture the layers over
/// it are there.
type SlotTake = ([u8; 3], f32, f32);

impl Volume {
    /// Dab `picture` as `dabs` say, a dab and its twins ([`Dab::twins`]),
    /// over the paint as it was before the stroke. Every voxel of `also`
    /// they do not reach is given that paint back. Returns the box they
    /// reached, for the next dab of the same gesture to pass as `also`.
    #[debug_requires(!dabs.is_empty())]
    pub fn dab(
        &mut self,
        picture: &Picture,
        dabs: &[Dab],
        also: Option<(IVec3, IVec3)>,
    ) -> (IVec3, IVec3) {
        let (lo, hi) = reach_of_all(dabs, picture.aspect(), self.voxel_size());
        let takes = self.dab_takes(
            dabs,
            picture.aspect(),
            ([0; 3], 0.0),
            |dab, uv| dab.shows(picture, uv).1,
            |dab, uv, facing| {
                let laid_here = dab.take(picture, uv, facing);
                (laid_here.1 > 1e-3).then_some(laid_here)
            },
        );
        // Twins are of one paint.
        let paint = dabs[0].paint.pigment();
        let holds = self.layers().active_holds();
        let done = self.lay_takes((lo, hi), takes, |(colour, take), before, free| {
            if take <= 0.0 {
                return before;
            }
            laid(before, Pigment { colour, ..paint }, holds, (take * free).clamp(0.0, 1.0))
        });
        // What the last dab of the gesture reached and this one does not is
        // given its paint back, as is the rest of a brick this one is in.
        if let Some((was_lo, was_hi)) = also {
            let (lo_all, hi_all) = (lo.min(was_lo), hi.max(was_hi));
            let mut rest: Vec<Visit> =
                visits_of(lo_all, hi_all).filter(|visit| !done.contains(&visit.coord)).collect();
            self.edit_paint_bricks(&mut rest, |(), _, _, _, _, before, _| before);
        }
        (lo, hi)
    }

    /// Dab a picture read as `slots`, each slot in its ink: its colour, on
    /// its layer. Issue 216: a slot given a metallic paint lays its pixels
    /// on a metal layer, and the rest on the decal's own.
    ///
    /// The layers are laid bottom to top so that the stack put together is
    /// the picture: a layer is given its share of the picture over the
    /// share the layers above it leave, `w / (1 - above)`, so that at a
    /// soft edge between a plain slot and a metallic one the plain layer is
    /// whole under the edge and the metal over it is as much as the edge is
    /// metal. The mask's protection and the opacity scale every share
    /// first, so that a picture half opaque is that much of the picture on
    /// every layer. One stroke,
    /// so one undo entry with each layer's own record, which
    /// [`Volume::begin_stroke`] opens on every layer there is: the layers
    /// must be made before it.
    #[debug_requires(inks.len() >= slots.colours.len())]
    #[debug_requires(inks.iter().all(|ink| self.layers().index_of(ink.layer).is_some()))]
    #[debug_requires(!dabs.is_empty())]
    pub fn dab_slots(&mut self, slots: &Slots, inks: &[SlotInk], dabs: &[Dab]) -> (IVec3, IVec3) {
        let (lo, hi) = reach_of_all(dabs, slots.aspect(), self.voxel_size());
        // Each slot's layer by its place in the stack, bottom first.
        let inks = &inks[..slots.colours.len()];
        // Twins are of one paint.
        let opacity = dabs[0].opacity();
        let mut places: Vec<usize> =
            inks.iter().filter_map(|ink| self.layers().index_of(ink.layer)).collect();
        places.sort_unstable();
        places.dedup();
        let group_of: Vec<Option<usize>> = inks
            .iter()
            .map(|ink| {
                let at = self.layers().index_of(ink.layer)?;
                places.iter().position(|place| *place == at)
            })
            .collect();
        for (group, place) in places.iter().enumerate() {
            // Which twin a voxel is given to is asked of the whole picture
            // and not of this layer's share, so that every layer says one.
            let takes = self.dab_takes(
                dabs,
                slots.aspect(),
                ([0_u8; 3], 0.0, 0.0),
                |dab, uv| dab.shows_slots(slots, inks, uv).1,
                |dab, uv, facing| {
                    slot_take(slots, inks, &group_of, group, uv, dab.edge(uv) * facing)
                },
            );
            if takes.is_empty() {
                continue;
            }
            let lay = |(colour, here, above): SlotTake, before, free: f32| {
                if here <= 0.0 || opacity <= 0.0 {
                    return before;
                }
                let free = free * opacity;
                let left = 1.0 - above * free;
                let take = if left > 1e-4 { here * free / left } else { 1.0 };
                let pigment = Pigment { colour, ..Pigment::PLAIN };
                laid(before, pigment, Holds::Colour, take.clamp(0.0, 1.0))
            };
            if *place == self.layers().active() {
                self.lay_takes((lo, hi), takes, lay);
            } else {
                let mut takes = Some(takes);
                self.edit_each_layer(|volume, at| {
                    if at == *place
                        && let Some(takes) = takes.take()
                    {
                        volume.lay_takes((lo, hi), takes, lay);
                    }
                });
            }
        }
        (lo, hi)
    }

    /// What each voxel a dab or a twin of it reaches takes, worked out a
    /// brick at a time and the bricks across every core: `take` is asked
    /// where on the picture a voxel is and how squarely the surface there
    /// faces the view, and says what it takes, or `None` for nothing. Where
    /// more than one of `dabs` reach a voxel, `amount`, how strong each is
    /// there face on, decides which it is of (`Dab::holds`). A brick that
    /// is empty space, or solid or empty throughout, holds no paint and is
    /// passed over whole. The first version asked every voxel of the box
    /// round the picture, solid and empty alike, with the trilinear
    /// gradient: 50 ms for one move of a decal 21 mm across, measured by
    /// `what_a_decal_costs` in the application.
    fn dab_takes<T: Copy + Send + Sync>(
        &self,
        dabs: &[Dab],
        aspect: f32,
        nothing: T,
        amount: impl Fn(&Dab, Vec2) -> f32 + Sync,
        take: impl Fn(&Dab, Vec2, f32) -> Option<T> + Sync,
    ) -> Vec<(BrickCoord, BrickTakes<T>)> {
        let voxel_size = self.voxel_size();
        let mut near: FxHashMap<BrickCoord, Vec<Reaching>> = FxHashMap::default();
        for dab in dabs {
            let along = dab.along.normalize_or_zero();
            if along == Vec3::ZERO || dab.size <= 0.0 {
                continue;
            }
            let (lo, hi) = dab.reach_of(aspect, voxel_size);
            for coord in bricks_between(BrickCoord::containing(lo).0, BrickCoord::containing(hi).0)
            {
                near.entry(coord).or_default().push(Reaching { dab, along, lo, hi });
            }
        }
        near.into_par_iter()
            .filter_map(|(coord, near)| {
                let values = match self.brick(coord)? {
                    Brick::Uniform(value) if !PaintField::paintable(*value) => return None,
                    brick => brick,
                };
                let origin = coord.origin();
                let (lo, hi) = near
                    .iter()
                    .fold((near[0].lo, near[0].hi), |(lo, hi), at| (lo.min(at.lo), hi.max(at.hi)));
                let (from, to) = (lo.max(origin), hi.min(coord.max_voxel()));
                if from.cmpgt(to).any() {
                    return None;
                }
                let mut takes = vec![nothing; BRICK_VOXELS];
                let mut any = false;
                for z in from.z..=to.z {
                    for y in from.y..=to.y {
                        for x in from.x..=to.x {
                            let voxel = IVec3::new(x, y, z);
                            let local = voxel - origin;
                            let index =
                                brick_index(local.x as usize, local.y as usize, local.z as usize);
                            let distance = match values {
                                Brick::Uniform(value) => *value,
                                Brick::Dense(data) => data[index],
                            };
                            if !PaintField::paintable(distance) {
                                continue;
                            }
                            let at = voxel.as_vec3() * voxel_size;
                            // The normal by central differences of the
                            // stored field: six voxels, where the
                            // trilinear gradient blends forty-eight. Asked
                            // once, and only of a voxel a dab reaches.
                            let normal = std::cell::LazyCell::new(|| {
                                let sample = |step: IVec3| self.sample_voxel(voxel + step);
                                Vec3::new(
                                    sample(IVec3::X) - sample(-IVec3::X),
                                    sample(IVec3::Y) - sample(-IVec3::Y),
                                    sample(IVec3::Z) - sample(-IVec3::Z),
                                )
                                .normalize_or_zero()
                            });
                            let mut held: Option<(f32, &Dab, Vec2, f32)> = None;
                            for Reaching { dab, along, .. } in &near {
                                let offset = at - dab.at;
                                if offset.dot(*along).abs() > dab.size * 0.5 {
                                    continue;
                                }
                                let Some(uv) = dab.uv_of(aspect, offset) else {
                                    continue;
                                };
                                let facing = speaks(*normal, -*along);
                                if facing <= 0.0 {
                                    continue;
                                }
                                // Alone, there is nothing to decide.
                                let holds = if near.len() == 1 {
                                    1.0
                                } else {
                                    Dab::holds(uv, amount(dab, uv) * facing)
                                };
                                if held.is_none_or(|(most, ..)| holds > most) {
                                    held = Some((holds, dab, uv, facing));
                                }
                            }
                            if let Some((_, dab, uv, facing)) = held
                                && let Some(taken) = take(dab, uv, facing)
                            {
                                takes[index] = taken;
                                any = true;
                            }
                        }
                    }
                }
                any.then_some((coord, takes))
            })
            .collect()
    }

    /// Lay what [`Self::dab_takes`] worked out on the paint field held, a
    /// brick at a time across every core, as a stroke is
    /// (`Volume::edit_paint_bricks`): `lay` is given what a voxel
    /// takes, the paint it had before the stroke, and how free of the mask
    /// it is, 0..=1. Returns the bricks it laid in.
    fn lay_takes<T: Copy + Send>(
        &mut self,
        (lo, hi): (IVec3, IVec3),
        takes: Vec<(BrickCoord, BrickTakes<T>)>,
        lay: impl Fn(T, Rgba, f32) -> Rgba + Sync,
    ) -> FxHashSet<BrickCoord> {
        let done: FxHashSet<BrickCoord> = takes.iter().map(|(coord, _)| *coord).collect();
        let mut visits: Vec<Visit<BrickTakes<T>>> = takes
            .into_iter()
            .map(|(coord, take)| {
                let origin = coord.origin();
                Visit { coord, lo: lo.max(origin), hi: hi.min(coord.max_voxel()), state: take }
            })
            .collect();
        self.edit_paint_bricks(&mut visits, |take, _, index, _, _, before, protection| {
            let free = free(protection);
            lay(take[index], before, free)
        });
        done
    }
}

/// What the layer `group` of a slotted dab takes at `uv` of the picture,
/// faded by `fade` (its soft edge and how squarely the surface faces the
/// view): the colour of its slots there, how much of the picture they are,
/// and how much the slots of the layers over it are. `None` where it takes
/// next to nothing.
#[debug_requires(group_of.len() == inks.len())]
fn slot_take(
    slots: &Slots,
    inks: &[SlotInk],
    group_of: &[Option<usize>],
    group: usize,
    uv: Vec2,
    fade: f32,
) -> Option<SlotTake> {
    let weights = slots.sample(uv.x, uv.y);
    let (mut here, mut above, mut colour) = (0.0, 0.0, [0.0_f32; 3]);
    for ((weight, ink), on) in weights.iter().zip(inks).zip(group_of) {
        let weight = weight * fade;
        match on {
            Some(on) if *on == group => {
                here += weight;
                for (channel, value) in colour.iter_mut().zip(ink.colour) {
                    *channel += weight * f32::from(value);
                }
            }
            Some(on) if *on > group => above += weight,
            _ => {}
        }
    }
    (here > 1e-3).then(|| (colour.map(|c| (c / here).round().clamp(0.0, 255.0) as u8), here, above))
}

/// The pictures that come with the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuiltInPicture {
    /// A white star outlined in black: a decal.
    Star,
    /// An eye, white, an iris and a pupil: a decal.
    Eye,
    /// Three rings, blue, white and red: a decal.
    Roundel,
    /// Diagonal stripes: a stamp.
    Hazard,
    /// Blotches: a stamp.
    Camo,
    /// A grid of dots: a stamp.
    Dots,
}

impl BuiltInPicture {
    pub const ALL: [BuiltInPicture; 6] = [
        BuiltInPicture::Star,
        BuiltInPicture::Eye,
        BuiltInPicture::Roundel,
        BuiltInPicture::Hazard,
        BuiltInPicture::Camo,
        BuiltInPicture::Dots,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BuiltInPicture::Star => "Star",
            BuiltInPicture::Eye => "Eye",
            BuiltInPicture::Roundel => "Roundel",
            BuiltInPicture::Hazard => "Hazard",
            BuiltInPicture::Camo => "Camo",
            BuiltInPicture::Dots => "Dots",
        }
    }

    /// Whether it is made to be a stamp rather than a decal.
    pub fn is_stamp(self) -> bool {
        matches!(self, BuiltInPicture::Hazard | BuiltInPicture::Camo | BuiltInPicture::Dots)
    }

    pub fn picture(self) -> Picture {
        const SIZE: usize = 128;
        const CLEAR: [u8; 4] = [0, 0, 0, 0];
        let centred = |u: f32, v: f32| Vec2::new(u - 0.5, v - 0.5) * 2.0;
        match self {
            BuiltInPicture::Star => Picture::from_fn(SIZE, SIZE, |u, v| {
                let p = centred(u, v);
                let angle = p.y.atan2(p.x) + std::f32::consts::FRAC_PI_2;
                // `rem_euclid` and not `fract`, which keeps the sign of a
                // negative angle and lost one of the five points: seen on a
                // screen.
                let point = (angle * 5.0 / std::f32::consts::TAU).rem_euclid(1.0);
                let spike = 1.0 - (point - 0.5).abs() * 2.0;
                let outer = 0.45 + 0.5 * spike.powf(2.2);
                let r = p.length();
                if r < outer - 0.08 {
                    [245, 245, 240, 255]
                } else if r < outer {
                    [15, 15, 18, 255]
                } else {
                    CLEAR
                }
            }),
            BuiltInPicture::Eye => Picture::from_fn(SIZE, SIZE / 2, |u, v| {
                let p = Vec2::new(u - 0.5, (v - 0.5) * 0.5) * 2.0;
                let lid = (p.x * p.x) + (p.y * 4.0).powi(2);
                let r = p.length();
                if lid > 1.0 {
                    CLEAR
                } else if r < 0.12 {
                    [8, 8, 10, 255]
                } else if r < 0.3 {
                    [60, 120, 50, 255]
                } else if lid > 0.85 {
                    [20, 12, 10, 255]
                } else {
                    [240, 235, 225, 255]
                }
            }),
            BuiltInPicture::Roundel => Picture::from_fn(SIZE, SIZE, |u, v| {
                let r = centred(u, v).length();
                if r > 1.0 {
                    CLEAR
                } else if r > 0.66 {
                    [25, 45, 110, 255]
                } else if r > 0.36 {
                    [240, 240, 235, 255]
                } else {
                    [190, 25, 30, 255]
                }
            }),
            BuiltInPicture::Hazard => Picture::from_fn(SIZE, SIZE, |u, v| {
                let stripe = ((u + v) * 4.0).fract() < 0.5;
                if stripe { [0, 0, 0, 255] } else { [255, 255, 255, 255] }
            }),
            BuiltInPicture::Camo => Picture::from_fn(SIZE, SIZE, |u, v| {
                let wave = (u * 9.0 + (v * 5.0).sin() * 1.3).sin()
                    + (v * 7.0 + (u * 6.0).cos() * 1.7).sin()
                    + ((u + v) * 13.0).sin() * 0.35;
                if wave > 0.4 { [0, 0, 0, 255] } else { [255, 255, 255, 255] }
            }),
            BuiltInPicture::Dots => Picture::from_fn(SIZE, SIZE, |u, v| {
                let cell = Vec2::new((u * 6.0).fract(), (v * 6.0).fract()) - Vec2::splat(0.5);
                if cell.length() < 0.28 { [0, 0, 0, 255] } else { [255, 255, 255, 255] }
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mask::PROTECTED;
    use crate::paint::field::BARE;
    use proptest::prelude::*;

    fn ball() -> Volume {
        let mut volume = Volume::new(0.5);
        volume.seed_sphere(Vec3::ZERO, 10.0);
        volume
    }

    /// A dab from +z at the front of the ball.
    fn front(size: f32, paint: DabPaint) -> Dab {
        Dab {
            at: Vec3::new(0.0, 0.0, 10.0),
            along: -Vec3::Z,
            right: Vec3::X,
            up: Vec3::Y,
            size,
            turn: 0.0,
            soft: 0.0,
            paint,
        }
    }

    const MIDDLE: IVec3 = IVec3::new(0, 0, 20);

    fn red_square() -> Picture {
        Picture::from_fn(8, 8, |_, _| [200, 20, 20, 255])
    }

    /// A decal lays its own colour where it lands and nowhere behind.
    #[test]
    fn a_decal_lays_its_colours_on_the_surface_it_meets() {
        let mut volume = ball();
        volume.begin_stroke();
        volume.dab(&red_square(), &[front(6.0, DabPaint::OWN)], None);
        assert_eq!(volume.paint().at(MIDDLE), [200, 20, 20, 255]);
        assert_eq!(volume.paint().at(-MIDDLE), BARE, "the back of the ball");
        assert_eq!(volume.paint().at(IVec3::new(0, 14, 13)), BARE, "outside the square");
    }

    /// A stamp lays the paint in hand where the picture is dark, and none
    /// where it is light.
    #[test]
    fn a_stamp_is_a_stencil_in_the_paint_in_hand() {
        let half =
            Picture::from_fn(
                16,
                16,
                |u, _| {
                    if u < 0.5 { [0, 0, 0, 255] } else { [255, 255, 255, 255] }
                },
            );
        let blue =
            Pigment { colour: [20, 40, 220], opacity: 1.0, mode: Mode::Paint, ..Pigment::PLAIN };
        let mut volume = ball();
        volume.begin_stroke();
        volume.dab(&half, &[front(8.0, DabPaint::Stamp(blue))], None);
        assert_eq!(volume.paint().at(IVec3::new(-4, 0, 19)), [20, 40, 220, 255]);
        assert_eq!(volume.paint().at(IVec3::new(4, 0, 19)), BARE);
    }

    /// A stamp of a varnish is previewed where the varnish shows once it is
    /// laid, and as strongly: a grey of the stencil under half a coat over a
    /// whole coat of another finish shows nothing (issue 509: it was drawn
    /// as though it laid some).
    #[test]
    fn a_stamp_of_a_varnish_is_previewed_as_it_is_laid() {
        use crate::paint::layers::Blend;
        // Black on the left, a grey that lays under half in the middle.
        let steps = Picture::from_fn(16, 16, |u, _| {
            let grey = if u < 0.33 { 0 } else { 170 };
            [grey, grey, grey, 255]
        });
        let varnish = |finish| Pigment { finish, ..Pigment::PLAIN };
        let dab = front(8.0, DabPaint::Stamp(varnish(Finish::Gloss)));
        for under in [None, Some(Finish::Matte), Some(Finish::Gloss)] {
            let mut volume = ball();
            volume.add_layer("Varnish", Blend::Varnish).expect("room");
            if let Some(under) = under {
                volume.coat(varnish(under));
            }
            let cells = [IVec3::new(-5, 0, 19), IVec3::new(4, 0, 19)];
            let before = cells.map(|cell| volume.paint().at(cell));
            let shown: Vec<f32> = cells
                .iter()
                .zip(before)
                .map(|(cell, before)| {
                    let offset = cell.as_vec3() * volume.voxel_size() - dab.at;
                    let uv = dab.uv(&steps, offset).expect("on the picture");
                    dab.shows_finish(&steps, uv, before, 1.0)
                })
                .collect();
            volume.begin_stroke();
            volume.dab(&steps, &[dab], None);
            for ((cell, shown), was) in cells.iter().zip(&shown).zip(before) {
                let after = volume.paint().at(*cell);
                let gloss = Finish::held(after) == Some(Finish::Gloss);
                let laid = if gloss { f32::from(after[3]) / 255.0 } else { 0.0 };
                assert!(
                    (laid - shown).abs() < 0.05,
                    "over {under:?} at {cell} it shows {shown} and lays {laid} on {was:?}"
                );
            }
            if under == Some(Finish::Matte) {
                assert!(shown[0] > 0.9 && shown[1] == 0.0, "the fixture: {shown:?}");
            }
        }
    }

    /// A picture in its own colours at half opacity lays half of itself, and
    /// it and a stamp are drawn at what they lay (issue 448).
    #[test]
    fn a_dab_lays_and_shows_the_opacity_it_has() {
        let picture = Picture::from_fn(8, 8, |_, _| [0, 0, 0, 255]);
        let blue = Pigment { colour: [20, 40, 220], opacity: 0.5, ..Pigment::PLAIN };
        for paint in [DabPaint::Own { opacity: 0.5 }, DabPaint::Stamp(blue)] {
            let mut volume = ball();
            volume.begin_stroke();
            let dab = front(6.0, paint);
            volume.dab(&picture, &[dab], None);
            let laid = volume.paint().at(MIDDLE)[3];
            assert!(laid.abs_diff(128) <= 1, "{paint:?} laid {laid}");
            let (_, shown) = dab.shows(&picture, Vec2::splat(0.5));
            assert_eq!(shown, 0.5, "{paint:?} is drawn otherwise");
        }
    }

    /// Dabbed again smaller within one stroke, the first dab's reach that
    /// the second does not reach is given its paint back.
    #[test]
    fn a_smaller_dab_gives_back_what_the_larger_took() {
        let mut volume = ball();
        let rim = IVec3::new(0, 6, 18);
        volume.begin_stroke();
        let reached = volume.dab(&red_square(), &[front(10.0, DabPaint::OWN)], None);
        assert_ne!(volume.paint().at(rim), BARE);
        volume.dab(&red_square(), &[front(4.0, DabPaint::OWN)], Some(reached));
        assert_eq!(volume.paint().at(rim), BARE, "the larger dab's rim stayed");
        assert_ne!(volume.paint().at(MIDDLE), BARE);
        let edit = volume.end_stroke().expect("a stroke");
        volume.apply_edit(edit);
        assert!(volume.paint().is_empty(), "the dab was not one undo");
    }

    /// The mask keeps a dab off.
    #[test]
    fn the_mask_keeps_a_dab_off() {
        let mut volume = ball();
        let (lo, hi) = (IVec3::splat(-30), IVec3::splat(30));
        volume.edit_mask(lo, hi, |_, at, _| if at.x > 0.0 { PROTECTED } else { 0 });
        volume.begin_stroke();
        volume.dab(&red_square(), &[front(8.0, DabPaint::OWN)], None);
        assert_eq!(volume.paint().at(IVec3::new(4, 0, 19)), BARE);
        assert_ne!(volume.paint().at(IVec3::new(-4, 0, 19)), BARE);
    }

    /// The star has five points: five runs of its outline round a circle
    /// through them.
    #[test]
    fn the_star_has_five_points() {
        let star = BuiltInPicture::Star.picture();
        let inked = |angle: f32| {
            let (u, v) = (0.5 + 0.4 * angle.cos(), 0.5 + 0.4 * angle.sin());
            let (x, y) = ((u * star.width as f32) as usize, (v * star.height as f32) as usize);
            star.rgba[y * star.width + x][3] > 0
        };
        let steps = 720;
        let runs = (0..steps)
            .filter(|step| {
                let angle = |s: usize| s as f32 / steps as f32 * std::f32::consts::TAU;
                inked(angle(*step)) && !inked(angle((*step + steps - 1) % steps))
            })
            .count();
        assert_eq!(runs, 5);
    }

    /// Every picture that comes with the application has something in it.
    #[test]
    fn every_built_in_picture_has_something_in_it() {
        for which in BuiltInPicture::ALL {
            let picture = which.picture();
            assert!(picture.rgba.iter().any(|pixel| pixel[3] > 0), "{which:?}");
            if which.is_stamp() {
                assert!(picture.rgba.iter().any(|pixel| pixel[0] < 50), "{which:?} has no dark");
                assert!(picture.rgba.iter().any(|pixel| pixel[0] > 200), "{which:?} has no light");
            }
        }
    }

    proptest! {
        /// A soft edge never lays more than a hard one, and the middle of a
        /// picture is never faded by its edge.
        #[test]
        fn a_soft_edge_only_fades(u in 0.0f32..1.0, v in 0.0f32..1.0, soft in 0.0f32..0.5) {
            let hard = front(4.0, DabPaint::OWN);
            let softer = Dab { soft, ..hard };
            let uv = Vec2::new(u, v);
            prop_assert!(softer.edge(uv) <= hard.edge(uv));
            prop_assert!((softer.edge(Vec2::splat(0.5)) - 1.0).abs() < 1e-6 || soft > 0.5);
        }

        /// Turning a dab a full turn lands every point where it was.
        #[test]
        fn a_point_of_the_picture_on_the_plane_is_that_point(
            u in crate::testing::float_in(0.01..0.99),
            v in crate::testing::float_in(0.01..0.99),
            turn in -3.0f32..3.0,
            size in 0.5f32..20.0,
        ) {
            let picture = Picture::from_fn(8, 4, |_, _| [255, 0, 0, 255]);
            let dab = Dab { turn, size, ..front(4.0, DabPaint::OWN) };
            let point = dab.on_plane(&picture, Vec2::new(u, v));
            let back = dab.uv(&picture, point - dab.at).expect("on the picture");
            prop_assert!((back - Vec2::new(u, v)).length() < 1e-3, "{:?} came back {:?}", (u, v), back);
        }

        #[test]
        fn a_full_turn_is_no_turn(x in -2.0f32..2.0, y in -2.0f32..2.0, turn in -3.0f32..3.0) {
            let picture = red_square();
            let one = Dab { turn, ..front(4.0, DabPaint::OWN) };
            let round = Dab { turn: turn + std::f32::consts::TAU, ..one };
            let offset = Vec3::new(x, y, 0.0);
            match (one.uv(&picture, offset), round.uv(&picture, offset)) {
                (Some(a), Some(b)) => prop_assert!((a - b).length() < 1e-3),
                (None, None) => {}
                (a, b) => prop_assert!(
                    a.or(b).is_some_and(|uv| uv.x.min(1.0 - uv.x).min(uv.y).min(1.0 - uv.y) < 1e-3),
                    "one is on the picture and the other not, away from its edge"
                ),
            }
        }
    }
}
